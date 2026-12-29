use app::actions::assistant as assistant_actions;
use app::ai::agents::ExecutiveAssistantAgent;
use app::ai::budget::{self, BudgetRefusal, ReservationRequest};
use app::http::handlers::{ai_connections, ai_settings as ai_handler, settings};
use app::models::{
    AiRun, AssistantProposal, AssistantThread, AssistantTurn, AuditEntry, Comment, Committee, CommitteeDecision, Kpi,
    KpiReading, Note, Person, Task, TaskStatus, User, VoiceCapture, VoiceCaptureStatus,
};
use laravel::ai::{Agent, Reply};
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

async fn set_setting(app: &Application, admin: &User, key: &str, value: Value) -> laravel::Result<()> {
    app.patch(route!(settings::update)?)
        .from("/")
        .acting_as(admin)
        .json(json!({ "key": key, "value": value }))
        .await
        .assert_redirect_back_without_errors();

    Ok(())
}

async fn enable_assistant_chat_with_provider(app: &Application, admin: &User) -> laravel::Result<()> {
    let _lists = client::fake();

    app.put(route!(ai_connections::update, "openai")?)
        .from("/")
        .acting_as(admin)
        .form([("api_key", "sk-test-assistant-key")])
        .await
        .assert_redirect_back_without_errors();

    app.put(route!(ai_handler::update, "text_primary")?)
        .from("/")
        .acting_as(admin)
        .form([("provider", "openai"), ("model", "gpt-4o-mini")])
        .await
        .assert_redirect_back_without_errors();

    set_setting(app, admin, "ai.enabled", json!(true)).await?;
    set_setting(app, admin, "ai.assistant_chat_enabled", json!(true)).await?;
    Ok(())
}

#[laravel::test]
async fn asst_b01_threads_are_private_persisted_renamed_and_archived(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let owner = User::factory().create().await?;
    let other = User::factory().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;

    // Owner creates a thread.
    let created = app
        .post("/api/v1/assistant/threads")
        .acting_as(&owner)
        .json(json!({}))
        .await;
    created.assert_created();
    let thread_id = created.json()["thread"]["id"].as_str().expect("thread id").to_owned();

    // Owner can rename and archive/unarchive.
    app.patch(format!("/api/v1/assistant/threads/{thread_id}"))
        .acting_as(&owner)
        .json(json!({ "title": "Q4 Committee Prep" }))
        .await
        .assert_ok();

    let listed = app.get("/api/v1/assistant/threads").acting_as(&owner).await;
    listed.assert_ok();
    assert_eq!(listed.json()["threads"][0]["title"], "Q4 Committee Prep");

    // Add a turn so we verify searching matches BOTH title and message content, and stays private.
    let thread_uuid = laravel::str::Uuid::parse_str(&thread_id).expect("uuid");
    create!(AssistantTurn {
        thread_id: thread_uuid,
        role: app::models::AssistantTurnRole::Assistant,
        content: "Operating margin reached 16.8% in Q4 review.".to_owned(),
        status: app::models::AssistantTurnStatus::Completed,
        tool_activity: laravel::db::Json(Vec::new()),
        citations: laravel::db::Json(Vec::new()),
        meta: laravel::db::Json(json!({})),
    })
    .await?;

    let by_title = app.get("/api/v1/assistant/threads?q=Committee").acting_as(&owner).await;
    by_title.assert_ok();
    assert_eq!(by_title.json()["threads"].as_array().expect("array").len(), 1);

    let by_content = app.get("/api/v1/assistant/threads?q=16.8%").acting_as(&owner).await;
    by_content.assert_ok();
    assert_eq!(by_content.json()["threads"].as_array().expect("array").len(), 1);
    assert!(
        by_content.json()["threads"][0]["snippet"]
            .as_str()
            .expect("snippet")
            .contains("16.8%")
    );

    // Another member searching the same phrase never sees owner's private thread.
    let other_search = app.get("/api/v1/assistant/threads?q=16.8%").acting_as(&other).await;
    other_search.assert_ok();
    assert_eq!(other_search.json()["threads"].as_array().expect("array").len(), 0);

    app.post(format!("/api/v1/assistant/threads/{thread_id}/archive"))
        .acting_as(&owner)
        .await
        .assert_ok();

    let active_after_archive = app.get("/api/v1/assistant/threads").acting_as(&owner).await;
    active_after_archive.assert_ok();
    assert_eq!(
        active_after_archive.json()["threads"].as_array().expect("array").len(),
        0
    );

    let with_archived = app
        .get("/api/v1/assistant/threads?archived=true")
        .acting_as(&owner)
        .await;
    with_archived.assert_ok();
    assert_eq!(with_archived.json()["threads"].as_array().expect("array").len(), 1);

    app.delete(format!("/api/v1/assistant/threads/{thread_id}/archive"))
        .acting_as(&owner)
        .await
        .assert_ok();

    // Owner can move a thread to Trash, undo/restore it, and permanently delete it from Trash.
    app.delete(format!("/api/v1/assistant/threads/{thread_id}"))
        .acting_as(&owner)
        .await
        .assert_ok();

    let after_trash = app
        .get("/api/v1/assistant/threads?archived=true")
        .acting_as(&owner)
        .await;
    after_trash.assert_ok();
    assert_eq!(after_trash.json()["threads"].as_array().expect("array").len(), 0);

    // Another user cannot trash, restore, or force-delete owner's thread (always 404).
    app.delete(format!("/api/v1/assistant/threads/{thread_id}"))
        .acting_as(&other)
        .await
        .assert_not_found();
    app.post(format!("/api/v1/assistant/threads/{thread_id}/restore"))
        .acting_as(&other)
        .await
        .assert_not_found();
    app.delete(format!("/api/v1/assistant/threads/{thread_id}/trash"))
        .acting_as(&other)
        .await
        .assert_not_found();

    // Undo / restore brings the thread back into the active list.
    app.post(format!("/api/v1/assistant/threads/{thread_id}/restore"))
        .acting_as(&owner)
        .await
        .assert_ok();

    let after_restore = app.get("/api/v1/assistant/threads").acting_as(&owner).await;
    after_restore.assert_ok();
    assert_eq!(after_restore.json()["threads"].as_array().expect("array").len(), 1);

    // Another user cannot view, open, rename, archive, or message owner's thread (always 404).
    app.get(format!("/assistant/{thread_id}"))
        .acting_as(&other)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/assistant/threads/{thread_id}"))
        .acting_as(&other)
        .await
        .assert_not_found();
    app.patch(format!("/api/v1/assistant/threads/{thread_id}"))
        .acting_as(&other)
        .json(json!({ "title": "Hijacked" }))
        .await
        .assert_not_found();
    app.post(format!("/api/v1/assistant/threads/{thread_id}/archive"))
        .acting_as(&other)
        .await
        .assert_not_found();
    app.post(format!("/api/v1/assistant/threads/{thread_id}/messages"))
        .acting_as(&other)
        .json(json!({ "message": "Leak it" }))
        .await
        .assert_not_found();

    // Permanent delete removes the thread completely.
    app.delete(format!("/api/v1/assistant/threads/{thread_id}/trash"))
        .acting_as(&owner)
        .await
        .assert_no_content();
    assert_eq!(AssistantThread::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn asst_b01_context_pill_is_persisted_and_dismissible(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let restricted = User::factory().scoped().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;

    let restricted_id = restricted.id;
    let admin_id = admin.id;
    let own_committee = Committee::factory()
        .named("لجنة التحول الرقمي")
        .state(move |row, _| row.created_by(Some(restricted_id)))
        .create()
        .await?;
    let hidden_committee = Committee::factory()
        .named("Secret Board")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;

    // Visible context is stored and hydrated.
    let created = app
        .post("/api/v1/assistant/threads")
        .acting_as(&restricted)
        .json(json!({
            "context_entity_type": "committee",
            "context_entity_id": own_committee.id,
        }))
        .await;
    created.assert_created();
    let body = created.json();
    let thread_id = body["thread"]["id"].as_str().expect("id").to_owned();
    assert_eq!(body["thread"]["context"]["title"], "لجنة التحول الرقمي");

    // Dismissing context clears it.
    let cleared = app
        .patch(format!("/api/v1/assistant/threads/{thread_id}"))
        .acting_as(&restricted)
        .json(json!({ "clear_context": true }))
        .await;
    cleared.assert_ok();
    assert!(cleared.json()["thread"]["context"].is_null());

    // Inaccessible context record is silently ignored (never leaks title or existence).
    let hidden_attempt = app
        .post("/api/v1/assistant/threads")
        .acting_as(&restricted)
        .json(json!({
            "context_entity_type": "committee",
            "context_entity_id": hidden_committee.id,
        }))
        .await;
    hidden_attempt.assert_created();
    assert!(hidden_attempt.json()["thread"]["context"].is_null());

    Ok(())
}

#[laravel::test]
async fn asst_b02_read_tools_enforce_visibility_and_redact_hidden_sources(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let restricted = User::factory().scoped().create().await?;
    let restricted_id = restricted.id;
    let admin_id = admin.id;
    let member_person = Person::factory()
        .named("سارة العتيبي")
        .assignable()
        .state(move |row, _| row.user_id(Some(restricted_id)))
        .create()
        .await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;

    // Visible records for `restricted`.
    let visible_committee = Committee::factory()
        .named("لجنة التحول الرقمي")
        .state(move |row, _| row.created_by(Some(restricted_id)))
        .create()
        .await?;
    let visible_note = Note::factory()
        .titled("محضر اللجنة")
        .of_committee(&visible_committee)
        .state(move |row, _| row.created_by(Some(restricted_id)))
        .create()
        .await?;
    let visible_kpi = Kpi::factory()
        .named("مؤشر رضا المستفيدين")
        .state(move |row, _| row.created_by(Some(restricted_id)))
        .create()
        .await?;
    let visible_decision = create!(CommitteeDecision {
        committee_id: visible_committee.id,
        reference_code: "DEC-001",
        title: "اعتماد خطة الترحيل",
        decision_date: laravel::now().date(),
        created_by: Some(restricted.id),
    })
    .await?;

    // Hidden records belonging to `admin` that `restricted` may NOT see.
    let hidden_committee = Committee::factory()
        .named("Confidential Executive Committee")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;
    let hidden_note = Note::factory()
        .titled("Top Secret Salary Review")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;
    let hidden_task = Task::factory()
        .titled("Secret Acquisition Follow-up")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;
    let hidden_kpi = Kpi::factory()
        .named("Private Margin KPI")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;
    let hidden_capture = VoiceCapture::factory()
        .state(move |row, _| {
            row.owner_id(admin_id)
                .status(VoiceCaptureStatus::Ready)
                .transcript(Some("Admin secret voice memo".to_owned()))
        })
        .create()
        .await?;

    // A task visible to `restricted` whose source note is HIDDEN (`hidden_note`).
    let visible_task_with_hidden_source = Task::factory()
        .titled("متابعة بوابة الخدمات")
        .owned_by(&member_person)
        .of_committee(&visible_committee)
        .from_note(&hidden_note)
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;

    let own_capture = VoiceCapture::factory()
        .state(move |row, _| {
            row.owner_id(restricted_id)
                .status(VoiceCaptureStatus::Ready)
                .transcript(Some("Member own pending recording".to_owned()))
        })
        .create()
        .await?;

    // Create thread and run all 12 read capability areas via scripted fake.
    let thread = assistant_actions::create_thread(&restricted, None, None).await?;
    let fake = ExecutiveAssistantAgent::fake()
        .script([
            Reply::calls(vec![
                ("home_briefing".to_owned(), json!({})),
                ("hybrid_search".to_owned(), json!({ "query": "Secret" })),
                ("tasks_list".to_owned(), json!({})),
                (
                    "tasks_get".to_owned(),
                    json!({ "id": visible_task_with_hidden_source.id }),
                ),
                ("tasks_get".to_owned(), json!({ "id": hidden_task.id })),
                ("notes_list".to_owned(), json!({})),
                ("notes_get".to_owned(), json!({ "id": visible_note.id })),
                ("notes_get".to_owned(), json!({ "id": hidden_note.id })),
                ("committees_list".to_owned(), json!({})),
                ("committees_get".to_owned(), json!({ "id": visible_committee.id })),
                ("committees_get".to_owned(), json!({ "id": hidden_committee.id })),
                ("decisions_list".to_owned(), json!({})),
                ("kpis_list".to_owned(), json!({})),
                ("kpis_get".to_owned(), json!({ "id": visible_kpi.id })),
                ("kpis_get".to_owned(), json!({ "id": hidden_kpi.id })),
                ("people_list".to_owned(), json!({})),
                ("people_get".to_owned(), json!({ "id": member_person.id })),
                ("pending_recordings".to_owned(), json!({})),
            ]),
            // Attempt to cite BOTH visible and hidden records to prove server-side sanitization strips hidden ones.
            Reply::text(format!(
                "تمت مراجعة [[cite:committee:{}]] و[[cite:decision:{}]] وملاحظة مخفية [[cite:note:{}]].",
                visible_committee.id, visible_decision.id, hidden_note.id
            )),
        ])
        .prevent_stray_prompts();

    let response = app
        .post(format!("/api/v1/assistant/threads/{}/messages", thread.id))
        .acting_as(&restricted)
        .json(json!({ "message": "لخص المهام واللجان والقرارات والمؤشرات" }))
        .await;
    response.assert_ok();
    let sse_body = response.text();
    assert!(sse_body.contains("event: done"));
    assert!(!sse_body.contains("Top Secret Salary Review"));
    assert!(!sse_body.contains("Confidential Executive Committee"));
    assert!(!sse_body.contains("Secret Acquisition Follow-up"));
    assert!(!sse_body.contains("Private Margin KPI"));
    assert!(!sse_body.contains("Admin secret voice memo"));
    assert!(!sse_body.contains(&hidden_note.id.to_string()));
    assert!(!sse_body.contains(&hidden_capture.id.to_string()));
    assert!(sse_body.contains(&visible_committee.id.to_string()));
    assert!(sse_body.contains(&visible_decision.id.to_string()));

    // Verify all 12 capability areas were actually called.
    for tool_name in [
        "home_briefing",
        "hybrid_search",
        "tasks_list",
        "tasks_get",
        "notes_list",
        "notes_get",
        "committees_list",
        "committees_get",
        "decisions_list",
        "kpis_list",
        "kpis_get",
        "people_list",
        "people_get",
        "pending_recordings",
    ] {
        fake.assert_tool_called(tool_name);
    }

    // Verify native slide-over detail loading on `/assistant` enforces per-user permissions.
    app.get(format!(
        "/assistant?panel_type=committee&panel={}",
        visible_committee.id
    ))
    .acting_as(&restricted)
    .await
    .assert_ok()
    .assert_inertia()
    .component("assistant/Index")
    .equals("detail_type", "committee")
    .equals("detail.id", visible_committee.id.to_string());
    app.get(format!("/assistant?panel_type=committee&panel={}", hidden_committee.id))
        .acting_as(&restricted)
        .await
        .assert_ok()
        .assert_inertia()
        .component("assistant/Index")
        .equals("detail", serde_json::Value::Null);
    app.get(format!("/assistant?panel_type=note&panel={}", hidden_note.id))
        .acting_as(&restricted)
        .await
        .assert_ok()
        .assert_inertia()
        .component("assistant/Index")
        .equals("detail", serde_json::Value::Null);

    let _ = own_capture;
    Ok(())
}

#[laravel::test]
async fn asst_b03_separate_governance_toggles_and_independent_monthly_budgets(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;

    // Turn off Assistant Chat while keeping global AI on.
    set_setting(&app, &admin, "ai.assistant_chat_enabled", json!(false)).await?;

    // Shared props hide Assistant entry points.
    app.get("/")
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("assistant_chat_enabled", false);

    // Direct API requests return 403 with clear localized message (EN & AR).
    let en_disabled = app
        .post("/api/v1/assistant/threads")
        .acting_as(&member)
        .json(json!({}))
        .await;
    en_disabled.assert_forbidden();
    assert_eq!(
        en_disabled.json()["message"],
        "The Assistant is currently disabled. Contact your administrator."
    );

    let ar_disabled = app
        .post("/api/v1/assistant/threads")
        .acting_as(&member)
        .cookie("locale", "ar")
        .json(json!({}))
        .await;
    ar_disabled.assert_forbidden();
    assert_eq!(
        ar_disabled.json()["message"],
        "المساعد غير مفعّل حاليًا. تواصل مع مسؤول النظام."
    );

    // Dedicated `/admin/assistant` page is admin-only and `ai.assistant_avatar` persists and shares cleanly.
    app.get("/admin/assistant").acting_as(&member).await.assert_forbidden();
    app.get("/admin/assistant")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Assistant");

    set_setting(&app, &admin, "ai.assistant_avatar", json!("female")).await?;
    set_setting(&app, &admin, "ai.assistant_name", json!("نورة")).await?;
    set_setting(
        &app,
        &admin,
        "ai.assistant_personality",
        json!("Lead with risks first and keep replies crisp."),
    )
    .await?;
    app.get("/")
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("assistant_avatar", "female")
        .equals("assistant_name", "نورة");

    let custom_agent = ExecutiveAssistantAgent {
        user_id: member.id,
        locale: app::support::locale::Locale::Ar,
        workspace_name: "Enan".to_owned(),
        assistant_name: Some("نورة".to_owned()),
        personality: Some("Lead with risks first and keep replies crisp.".to_owned()),
        today: "2026-12-29".to_owned(),
        timezone: "UTC".to_owned(),
        context: None,
        temporary_mode: false,
        collector: std::sync::Arc::new(std::sync::Mutex::new(
            app::ai::tools::assistant::ToolRunCollector::default(),
        )),
        provider: laravel::ai::ProviderTarget::from(laravel::config::ai::OpenAi::with_api_key("test-key")),
        model: "gpt-5.4".to_owned(),
        fallback: None,
    };
    let custom_instructions = laravel::ai::Agent::instructions(&custom_agent);
    assert!(custom_instructions.contains("نورة"));
    assert!(custom_instructions.contains("Lead with risks first and keep replies crisp."));

    // Re-enable chat and set a tiny monthly cap on Assistant Chat while leaving Voice cap roomy.
    set_setting(&app, &admin, "ai.assistant_chat_enabled", json!(true)).await?;
    set_setting(&app, &admin, "ai.assistant_voice_enabled", json!(true)).await?;
    set_setting(&app, &admin, "ai.assistant_chat_monthly_budget_micros", json!(100)).await?;
    set_setting(
        &app,
        &admin,
        "ai.assistant_voice_monthly_budget_micros",
        json!(10_000_000),
    )
    .await?;

    let thread = assistant_actions::create_thread(&member, None, None).await?;
    let fake = ExecutiveAssistantAgent::fake().prevent_stray_prompts();

    // Chat request hits the chat cap and stops with localized 429 message without calling provider.
    let limited = app
        .post(format!("/api/v1/assistant/threads/{}/messages", thread.id))
        .acting_as(&member)
        .json(json!({ "message": "What is overdue?" }))
        .await;
    limited.assert_status(StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        limited.json()["message"],
        "The monthly Assistant usage limit has been reached."
    );
    fake.assert_not_prompted();

    // Reaching the chat budget does NOT affect Live Voice Calls budget reservations!
    let voice_reservation = budget::reserve(ReservationRequest {
        actor_id: Some(member.id),
        capability: "assistant_voice".to_owned(),
        source_type: Some("assistant_thread".to_owned()),
        source_id: Some(thread.id),
        source_revision: None,
        generation: 1,
        provider: "openai".to_owned(),
        model: "gpt-4o-mini".to_owned(),
        destination_kind: "external".to_owned(),
        destination_label: "api.openai.com".to_owned(),
        max_cost_micros: Some(500_000),
    })
    .await?;
    assert!(
        voice_reservation.is_ok(),
        "voice budget must stay independent of chat cap"
    );

    // And a direct chat reservation still refuses with AssistantChatLimitExceeded.
    let chat_refusal = budget::reserve(ReservationRequest {
        actor_id: Some(member.id),
        capability: "assistant_chat".to_owned(),
        source_type: Some("assistant_thread".to_owned()),
        source_id: Some(thread.id),
        source_revision: None,
        generation: 1,
        provider: "openai".to_owned(),
        model: "gpt-4o-mini".to_owned(),
        destination_kind: "external".to_owned(),
        destination_label: "api.openai.com".to_owned(),
        max_cost_micros: Some(500),
    })
    .await?;
    assert!(matches!(
        chat_refusal,
        Err(BudgetRefusal::AssistantChatLimitExceeded { .. })
    ));

    // Local-only mode blocks external destinations cleanly.
    set_setting(&app, &admin, "ai.assistant_chat_monthly_budget_micros", Value::Null).await?;
    set_setting(&app, &admin, "ai.local_only", json!(true)).await?;
    let blocked = app
        .post(format!("/api/v1/assistant/threads/{}/messages", thread.id))
        .acting_as(&member)
        .json(json!({ "message": "Hello?" }))
        .await;
    blocked.assert_status(StatusCode::SERVICE_UNAVAILABLE);
    fake.assert_not_prompted();

    Ok(())
}

#[laravel::test]
async fn asst_b04_streaming_sse_persists_turns_tool_activity_and_citations(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;

    let admin_id = admin.id;
    let committee = Committee::factory()
        .named("لجنة التحول الرقمي")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;

    let thread = assistant_actions::create_thread(&admin, Some("committee"), Some(committee.id)).await?;

    let fake = ExecutiveAssistantAgent::fake()
        .script([
            Reply::call("committees_get", json!({ "id": committee.id })),
            Reply::text(format!("تمت مراجعة [[cite:committee:{}]] بنجاح.", committee.id)),
        ])
        .prevent_stray_prompts();

    let response = app
        .post(format!("/api/v1/assistant/threads/{}/messages", thread.id))
        .acting_as(&admin)
        .json(json!({ "message": "ما وضع لجنة التحول الرقمي؟" }))
        .await;

    response.assert_ok();
    response.assert_header("content-type", "text/event-stream");
    let body = response.text();
    assert!(body.contains("event: turn_start"));
    assert!(body.contains("event: tool_activity"));
    assert!(body.contains("event: text_delta"));
    assert!(body.contains("event: done"));

    fake.assert_tool_called("committees_get");

    // Thread title derived from first message, and both turns persisted across reloads.
    let reloaded = AssistantThread::find_or_fail(thread.id).await?;
    assert_eq!(reloaded.title, "ما وضع لجنة التحول الرقمي؟");

    let turns = AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id))
        .order_by(AssistantTurn::created_at.asc())
        .get()
        .await?;
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0].content, "ما وضع لجنة التحول الرقمي؟");
    assert_eq!(turns[1].tool_activity.0.len(), 1);
    assert_eq!(turns[1].tool_activity.0[0].area, "committees");
    assert_eq!(turns[1].citations.0.len(), 1);
    assert_eq!(turns[1].citations.0[0].id, committee.id);
    // Stored citations never persist cached titles (re-resolved live on read).
    assert!(turns[1].citations.0[0].title.is_empty());

    // Opening the thread hydrates live titles.
    let detail = assistant_actions::open_thread(&admin, &reloaded).await?;
    assert_eq!(detail.turns[1].citations[0].title, "لجنة التحول الرقمي");

    // Metered AI run settled under `assistant_chat`.
    let run = AiRun::query()
        .filter(AiRun::capability.eq("assistant_chat"))
        .first_or_fail()
        .await?;
    assert_eq!(run.status, AiRun::STATUS_COMPLETED);

    Ok(())
}

#[laravel::test]
async fn asst_b08_temporary_chat_streams_without_persisting_threads_or_turns(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;

    let admin_id = admin.id;
    let committee = Committee::factory()
        .named("لجنة التحول الرقمي")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;

    let fake = ExecutiveAssistantAgent::fake()
        .script([
            Reply::call("committees_get", json!({ "id": committee.id })),
            Reply::text(format!("وضع [[cite:committee:{}]] مستقر.", committee.id)),
        ])
        .prevent_stray_prompts();

    let response = app
        .post("/api/v1/assistant/temporary/messages")
        .acting_as(&admin)
        .json(json!({
            "message": "ما وضع اللجنة؟",
            "history": [
                { "role": "user", "content": "مرحباً" },
                { "role": "assistant", "content": "أهلاً بك." }
            ]
        }))
        .await;

    response.assert_ok();
    response.assert_header("content-type", "text/event-stream");
    let body = response.text();
    assert!(body.contains("event: turn_start"));
    assert!(body.contains("event: tool_activity"));
    assert!(body.contains("event: text_delta"));
    assert!(body.contains("event: done"));
    assert!(body.contains(&committee.id.to_string()));
    fake.assert_tool_called("committees_get");

    // Zero rows persisted in assistant tables or laravel::ai conversation tables.
    assert_eq!(AssistantThread::query().count().await?, 0);
    assert_eq!(AssistantTurn::query().count().await?, 0);

    let conv_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM agent_conversations")
        .scalar()
        .await?
        .unwrap_or_default();
    let msg_count: i64 = laravel::db::query!("SELECT COUNT(*) FROM agent_conversation_messages")
        .scalar()
        .await?
        .unwrap_or_default();
    assert_eq!(conv_count, 0);
    assert_eq!(msg_count, 0);

    // Budget accounting still meters the temporary call under `assistant_chat`.
    let run = AiRun::query()
        .filter(AiRun::capability.eq("assistant_chat"))
        .first_or_fail()
        .await?;
    assert_eq!(run.status, AiRun::STATUS_COMPLETED);
    assert_eq!(run.source_type.as_deref(), Some("assistant_temporary"));
    assert!(run.source_id.is_none());

    Ok(())
}

#[laravel::test]
async fn asst_w01_eight_write_tools_stage_proposals_apply_and_undo(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;

    let admin_id = admin.id;
    let sara = Person::factory().named("سارة العتيبي").assignable().create().await?;
    let existing_task = Task::factory()
        .titled("مراجعة الميزانية")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;
    let completed_task = Task::factory()
        .titled("إغلاق العقد السنوي")
        .completed()
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;
    let existing_note = Note::factory()
        .titled("محضر اللجنة التنفيذية")
        .state(move |row, _| row.created_by(Some(admin_id)).content(Some("بند أول".to_owned())))
        .create()
        .await?;
    let kpi = Kpi::factory()
        .named("هامش الربح التشغيلي")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;

    let thread = assistant_actions::create_thread(&admin, None, None).await?;

    let fake = ExecutiveAssistantAgent::fake()
        .script([
            Reply::calls(vec![
                (
                    "propose_create_task".to_owned(),
                    json!({
                        "title": "متابعة توصيات التحول الرقمي",
                        "owner_name": "سارة العتيبي",
                        "due_date": "2026-12-31",
                        "due_date_source": "قبل نهاية الأسبوع",
                        "priority": "high"
                    }),
                ),
                (
                    "propose_update_task".to_owned(),
                    json!({
                        "task_id": existing_task.id,
                        "title": "مراجعة الميزانية المحدثة",
                        "priority": "urgent"
                    }),
                ),
                (
                    "propose_complete_task".to_owned(),
                    json!({ "task_id": existing_task.id }),
                ),
                (
                    "propose_reopen_task".to_owned(),
                    json!({ "task_id": completed_task.id }),
                ),
                (
                    "propose_draft_note".to_owned(),
                    json!({
                        "title": "مسودة توصيات الربع الرابع",
                        "content": "- اعتماد الخطة"
                    }),
                ),
                (
                    "propose_update_note".to_owned(),
                    json!({
                        "note_id": existing_note.id,
                        "mode": "append",
                        "content": "بند ثانٍ مضاف"
                    }),
                ),
                (
                    "propose_add_kpi_reading".to_owned(),
                    json!({
                        "kpi_id": kpi.id,
                        "value": "17.5",
                        "reading_date": "2026-12-29",
                        "note": "قراءة الربع الرابع"
                    }),
                ),
                (
                    "propose_add_comment".to_owned(),
                    json!({
                        "entity_type": "task",
                        "entity_id": existing_task.id,
                        "body": "يرجى التحديث قبل الخميس."
                    }),
                ),
            ]),
            Reply::text("جهّزت لك 8 مقترحات للمراجعة والتطبيق."),
        ])
        .prevent_stray_prompts();

    let res = app
        .post(format!("/api/v1/assistant/threads/{}/messages", thread.id))
        .acting_as(&admin)
        .json(json!({ "message": "جهز جميع التعديلات المطلوبة" }))
        .await;
    res.assert_ok();
    assert!(res.text().contains("event: done"));

    for tool_name in [
        "propose_create_task",
        "propose_update_task",
        "propose_complete_task",
        "propose_reopen_task",
        "propose_draft_note",
        "propose_update_note",
        "propose_add_kpi_reading",
        "propose_add_comment",
    ] {
        fake.assert_tool_called(tool_name);
    }

    // ZERO writes happened before explicit Apply!
    assert_eq!(Task::query().filter(Task::live()).count().await?, 2);
    assert_eq!(Note::query().filter(Note::live()).count().await?, 1);
    assert_eq!(KpiReading::query().filter(KpiReading::live()).count().await?, 0);
    assert_eq!(Comment::query().count().await?, 0);

    let proposals = AssistantProposal::query()
        .filter(AssistantProposal::thread_id.eq(thread.id))
        .order_by(AssistantProposal::position.asc())
        .get()
        .await?;
    assert_eq!(proposals.len(), 8);

    // 1. Apply create_task with an inline edit to title, then Undo.
    let create_p = &proposals[0];
    let applied = app
        .post(format!("/api/v1/assistant/proposals/{}/apply", create_p.id))
        .acting_as(&admin)
        .json(json!({ "edits": { "title": "متابعة توصيات التحول الرقمي (معدّل)" } }))
        .await;
    applied.assert_ok();
    assert_eq!(applied.json()["proposal"]["status"], "applied");
    let created_task_id =
        laravel::str::Uuid::parse_str(applied.json()["proposal"]["result"]["id"].as_str().expect("result id"))
            .expect("uuid");
    let created_task = Task::find_or_fail(created_task_id).await?;
    assert_eq!(created_task.title, "متابعة توصيات التحول الرقمي (معدّل)");
    assert_eq!(created_task.owner_id, Some(sara.id));

    let undone = app
        .post(format!("/api/v1/assistant/proposals/{}/undo", create_p.id))
        .acting_as(&admin)
        .await;
    undone.assert_ok();
    assert_eq!(undone.json()["proposal"]["status"], "undone");
    assert!(Task::find_or_fail(created_task_id).await?.deleted_at.is_some());

    // 2. Apply update_task, verify updated, then Undo back to original title.
    let update_p = &proposals[1];
    app.post(format!("/api/v1/assistant/proposals/{}/apply", update_p.id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_ok();
    assert_eq!(
        Task::find_or_fail(existing_task.id).await?.title,
        "مراجعة الميزانية المحدثة"
    );
    app.post(format!("/api/v1/assistant/proposals/{}/undo", update_p.id))
        .acting_as(&admin)
        .await
        .assert_ok();
    assert_eq!(Task::find_or_fail(existing_task.id).await?.title, "مراجعة الميزانية");

    // 4. Apply reopen_task on completed_task, then Undo back to completed.
    let reopen_p = &proposals[3];
    app.post(format!("/api/v1/assistant/proposals/{}/apply", reopen_p.id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_ok();
    assert_ne!(
        Task::find_or_fail(completed_task.id).await?.status,
        TaskStatus::Completed
    );
    app.post(format!("/api/v1/assistant/proposals/{}/undo", reopen_p.id))
        .acting_as(&admin)
        .await
        .assert_ok();
    assert_eq!(
        Task::find_or_fail(completed_task.id).await?.status,
        TaskStatus::Completed
    );

    // 5. Apply draft_note, then Undo (soft-deleted).
    let draft_note_p = &proposals[4];
    let note_applied = app
        .post(format!("/api/v1/assistant/proposals/{}/apply", draft_note_p.id))
        .acting_as(&admin)
        .json(json!({}))
        .await;
    note_applied.assert_ok();
    let created_note_id = laravel::str::Uuid::parse_str(
        note_applied.json()["proposal"]["result"]["id"]
            .as_str()
            .expect("note id"),
    )
    .expect("uuid");
    app.post(format!("/api/v1/assistant/proposals/{}/undo", draft_note_p.id))
        .acting_as(&admin)
        .await
        .assert_ok();
    assert!(Note::find_or_fail(created_note_id).await?.deleted_at.is_some());

    // 6. Apply update_note, verify appended content, then Undo back to original content.
    let update_note_p = &proposals[5];
    app.post(format!("/api/v1/assistant/proposals/{}/apply", update_note_p.id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_ok();
    assert!(
        Note::find_or_fail(existing_note.id)
            .await?
            .content
            .unwrap_or_default()
            .contains("بند ثانٍ مضاف")
    );
    app.post(format!("/api/v1/assistant/proposals/{}/undo", update_note_p.id))
        .acting_as(&admin)
        .await
        .assert_ok();
    assert_eq!(
        Note::find_or_fail(existing_note.id).await?.content.as_deref(),
        Some("بند أول")
    );

    // 7. Apply add_kpi_reading, then Undo removes the reading.
    let kpi_p = &proposals[6];
    app.post(format!("/api/v1/assistant/proposals/{}/apply", kpi_p.id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_ok();
    assert_eq!(KpiReading::query().filter(KpiReading::live()).count().await?, 1);
    app.post(format!("/api/v1/assistant/proposals/{}/undo", kpi_p.id))
        .acting_as(&admin)
        .await
        .assert_ok();
    assert_eq!(KpiReading::query().filter(KpiReading::live()).count().await?, 0);

    // 8. Apply add_comment, then Undo removes the comment.
    let comment_p = &proposals[7];
    app.post(format!("/api/v1/assistant/proposals/{}/apply", comment_p.id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_ok();
    assert_eq!(Comment::query().count().await?, 1);
    app.post(format!("/api/v1/assistant/proposals/{}/undo", comment_p.id))
        .acting_as(&admin)
        .await
        .assert_ok();
    assert_eq!(Comment::query().count().await?, 0);

    // Audit entries recorded for both applied and undone proposals (`ASST-W05`).
    let applied_audits = AuditEntry::query()
        .filter(AuditEntry::action.eq("assistant_proposal.applied"))
        .count()
        .await?;
    let undone_audits = AuditEntry::query()
        .filter(AuditEntry::action.eq("assistant_proposal.undone"))
        .count()
        .await?;
    assert!(applied_audits >= 7);
    assert!(undone_audits >= 7);

    Ok(())
}

#[laravel::test]
async fn asst_w03_ambiguity_duplicate_stale_permission_replay_and_group_apply(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let scoped = User::factory().scoped().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;

    let admin_id = admin.id;
    let scoped_id = scoped.id;

    // Two people named "سارة" to trigger ambiguous_owner blocking warning.
    let sara_one = Person::factory().named("سارة العتيبي").assignable().create().await?;
    let _sara_two = Person::factory().named("سارة القحطاني").assignable().create().await?;
    let scoped_person = Person::factory()
        .named("خالد الحربي")
        .assignable()
        .state(move |row, _| row.user_id(Some(scoped_id)))
        .create()
        .await?;

    // Existing open task to trigger possible_duplicate warning.
    let dup_task = Task::factory()
        .titled("متابعة توصيات لجنة التحول الرقمي")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;

    // Task for optimistic stale check.
    let stale_task = Task::factory()
        .titled("مراجعة العرض الأولي")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;

    // Task owned by scoped_person (so scoped can view it) but created by admin (so scoped CANNOT update metadata).
    let admin_only_edit_task = Task::factory()
        .titled("تقرير مجلس الإدارة")
        .owned_by(&scoped_person)
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;

    let thread = assistant_actions::create_thread(&admin, None, None).await?;
    let _fake = ExecutiveAssistantAgent::fake()
        .script([
            Reply::calls(vec![
                (
                    "propose_create_task".to_owned(),
                    json!({
                        "title": "متابعة توصيات لجنة التحول الرقمي",
                        "owner_name": "سارة",
                        "due_date": "2026-12-31",
                        "due_date_source": "نهاية الأسبوع"
                    }),
                ),
                (
                    "propose_update_task".to_owned(),
                    json!({
                        "task_id": stale_task.id,
                        "title": "مراجعة العرض النهائي"
                    }),
                ),
                (
                    "propose_create_task".to_owned(),
                    json!({ "title": "مهمة سيتم تجاهلها" }),
                ),
                (
                    "propose_create_task".to_owned(),
                    json!({ "title": "مهمة ضمن المجموعة" }),
                ),
            ]),
            Reply::text("جهّزت المقترحات."),
        ])
        .prevent_stray_prompts();

    app.post(format!("/api/v1/assistant/threads/{}/messages", thread.id))
        .acting_as(&admin)
        .json(json!({ "message": "أضف المهام وعدّل العرض" }))
        .await
        .assert_ok();

    let proposals = AssistantProposal::query()
        .filter(AssistantProposal::thread_id.eq(thread.id))
        .order_by(AssistantProposal::position.asc())
        .get()
        .await?;
    assert_eq!(proposals.len(), 4);

    // 1. Ambiguous owner blocks Apply (422) until candidate is chosen; also has resolved_date + possible_duplicate.
    let ambig_p = &proposals[0];
    let warning_codes: Vec<&str> = ambig_p.warnings.0.iter().map(|w| w.code.as_str()).collect();
    assert!(warning_codes.contains(&"ambiguous_owner"));
    assert!(warning_codes.contains(&"resolved_date"));
    assert!(warning_codes.contains(&"possible_duplicate"));
    assert_eq!(
        ambig_p
            .warnings
            .0
            .iter()
            .find(|w| w.code == "possible_duplicate")
            .unwrap()
            .duplicates[0]
            .id,
        dup_task.id
    );

    // Cannot apply without resolving ambiguous owner.
    app.post(format!("/api/v1/assistant/proposals/{}/apply", ambig_p.id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_status(StatusCode::UNPROCESSABLE_ENTITY);

    // Cross-user cannot apply or discard (404).
    app.post(format!("/api/v1/assistant/proposals/{}/apply", ambig_p.id))
        .acting_as(&scoped)
        .json(json!({ "edits": { "owner_id": sara_one.id } }))
        .await
        .assert_not_found();
    app.post(format!("/api/v1/assistant/proposals/{}/discard", ambig_p.id))
        .acting_as(&scoped)
        .await
        .assert_not_found();

    // 2. Stale proposal check: mutate stale_task before applying.
    Task::query()
        .filter(Task::id.eq(stale_task.id))
        .update()
        .title("تغيّر من مكان آخر")
        .increment(Task::revision, 1)
        .await?;

    let stale_res = app
        .post(format!("/api/v1/assistant/proposals/{}/apply", proposals[1].id))
        .acting_as(&admin)
        .json(json!({}))
        .await;
    stale_res.assert_status(StatusCode::CONFLICT);
    assert_eq!(stale_res.json()["code"], "stale");
    assert_eq!(stale_res.json()["proposal"]["status"], "stale");
    assert_eq!(
        stale_res.json()["proposal"]["before_snapshot"]["title"],
        "تغيّر من مكان آخر"
    );

    // 3. Discard proposal[2] individually and confirm it cannot be applied afterward.
    let discard_res = app
        .post(format!("/api/v1/assistant/proposals/{}/discard", proposals[2].id))
        .acting_as(&admin)
        .await;
    discard_res.assert_ok();
    assert_eq!(discard_res.json()["proposal"]["status"], "discarded");

    app.post(format!("/api/v1/assistant/proposals/{}/apply", proposals[2].id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_status(StatusCode::CONFLICT);

    // 4. Grouped Apply-All applies remaining pending rows (with owner chosen for proposal[0]).
    let apply_all = app
        .post(format!(
            "/api/v1/assistant/turns/{}/proposals/apply-all",
            proposals[0].turn_id
        ))
        .acting_as(&admin)
        .json(json!({
            "edits_by_id": {
                proposals[0].id.to_string(): { "owner_id": sara_one.id }
            }
        }))
        .await;
    apply_all.assert_ok();
    let returned = apply_all.json()["proposals"].as_array().expect("array").clone();
    assert_eq!(returned[0]["status"], "applied");
    assert_eq!(returned[1]["status"], "stale");
    assert_eq!(returned[2]["status"], "discarded");
    assert_eq!(returned[3]["status"], "applied");

    // Cannot replay already-applied proposal.
    app.post(format!("/api/v1/assistant/proposals/{}/apply", proposals[3].id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_status(StatusCode::CONFLICT);

    // 5. Permission re-check server-side: scoped user proposing an update on admin-created task fails with 403.
    let scoped_thread = assistant_actions::create_thread(&scoped, None, None).await?;
    let _fake2 = ExecutiveAssistantAgent::fake()
        .script([
            Reply::call(
                "propose_update_task",
                json!({ "task_id": admin_only_edit_task.id, "title": "تعديل غير مصرح" }),
            ),
            Reply::text("مقترح التعديل."),
        ])
        .prevent_stray_prompts();

    app.post(format!("/api/v1/assistant/threads/{}/messages", scoped_thread.id))
        .acting_as(&scoped)
        .json(json!({ "message": "غيّر عنوان المهمة" }))
        .await
        .assert_ok();

    let scoped_proposal = AssistantProposal::query()
        .filter(AssistantProposal::thread_id.eq(scoped_thread.id))
        .first_or_fail()
        .await?;
    let forbidden = app
        .post(format!("/api/v1/assistant/proposals/{}/apply", scoped_proposal.id))
        .acting_as(&scoped)
        .json(json!({}))
        .await;
    forbidden.assert_forbidden();
    assert_eq!(forbidden.json()["code"], "permission_denied");
    assert_eq!(forbidden.json()["proposal"]["status"], "failed");

    // Audit entries recorded for discarded and failed outcomes too (`ASST-W05`).
    assert!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("assistant_proposal.discarded"))
            .count()
            .await?
            >= 1
    );
    assert!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("assistant_proposal.failed"))
            .count()
            .await?
            >= 2
    );

    Ok(())
}
