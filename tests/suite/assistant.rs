use app::actions::assistant as assistant_actions;
use app::actions::assistant_proposals as proposal_actions;
use app::actions::kpis as kpi_actions;
use app::ai::agents::ExecutiveAssistantAgent;
use app::ai::budget::{self, BudgetRefusal, ReservationRequest, StreamHold};
use app::http::handlers::{ai_connections, ai_settings as ai_handler, settings};
use app::models::{
    AiRun, AssistantProposal, AssistantThread, AssistantTurn, AssistantTurnRole, AssistantTurnStatus, AuditEntry,
    Comment, Committee, CommitteeDecision, Kpi, KpiReading, KpiTarget, Note, Person, Task, TaskStatus, User,
    VoiceCapture, VoiceCaptureStatus,
};
use laravel::ai::{Agent, Reply};
use laravel::http::client;
use laravel::model::create;
use laravel::stream::StreamExt;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

pub(crate) async fn set_setting(app: &Application, admin: &User, key: &str, value: Value) -> laravel::Result<()> {
    app.patch(route!(settings::update)?)
        .from("/")
        .acting_as(admin)
        .json(json!({ "key": key, "value": value }))
        .await
        .assert_redirect_back_without_errors();

    Ok(())
}

pub(crate) async fn enable_assistant_chat_with_provider(app: &Application, admin: &User) -> laravel::Result<()> {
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
async fn asst_b09_a_chat_with_an_action_to_review_says_so(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let thread = assistant_actions::create_thread(&admin, None, None).await?;
    let quiet = assistant_actions::create_thread(&admin, None, None).await?;
    let turn = create!(AssistantTurn {
        thread_id: thread.id,
        role: AssistantTurnRole::Assistant,
        content: "Ready.".to_owned(),
        status: AssistantTurnStatus::Completed,
        tool_activity: laravel::db::Json(Vec::new()),
        citations: laravel::db::Json(Vec::new()),
        meta: laravel::db::Json(json!({})),
    })
    .await?;
    let mut proposal = create!(AssistantProposal {
        user_id: admin.id,
        thread_id: thread.id,
        turn_id: turn.id,
        kind: app::models::AssistantProposalKind::CreateTask,
    })
    .await?;

    let waiting = async || -> laravel::Result<Vec<laravel::str::Uuid>> {
        let threads = assistant_actions::list_threads(&admin, false).await?;
        Ok(threads.iter().filter(|row| row.to_review).map(|row| row.id).collect())
    };
    assert_eq!(waiting().await?, [thread.id]);
    assert_eq!(assistant_actions::list_threads(&admin, false).await?.len(), 2);
    assert_ne!(quiet.id, thread.id);

    laravel::model::update!(proposal {
        status: app::models::AssistantProposalStatus::Discarded
    })
    .await?;
    assert!(waiting().await?.is_empty());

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

/// What the tools hand to the AI, not only what the reader is shown of it.
#[laravel::test]
async fn asst_b02_the_ai_is_never_given_what_the_reader_may_not_see(_app: Application) -> laravel::Result<()> {
    use app::ai::tools::{assistant as reads, assistant_writes as writes};

    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let (admin_id, member_id) = (admin.id, member.id);
    let person = Person::factory()
        .named("Sara")
        .assignable()
        .state(move |row, _| row.user_id(Some(member_id)))
        .create()
        .await?;
    let colleague = Person::factory().named("Omar").assignable().create().await?;

    let committee = Committee::factory()
        .named("SECRET committee")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;
    let note = Note::factory()
        .titled("SECRET note")
        .of_committee(&committee)
        .state(move |row, _| {
            row.created_by(Some(admin_id))
                .content(Some("SECRET minutes".to_owned()))
        })
        .create()
        .await?;
    let kpi = Kpi::factory()
        .named("SECRET kpi")
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;
    create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: "SECRET-001",
        title: "SECRET decision",
        decision_date: laravel::now().date(),
        created_by: Some(admin.id),
    })
    .await?;
    let task = Task::factory()
        .titled("SECRET task")
        .owned_by(&colleague)
        .of_committee(&committee)
        .from_note(&note)
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;
    // One the member has a part in: they see its title and their own part, and nothing else of it.
    let shared = Task::factory()
        .titled("Shared parent")
        .owned_by(&colleague)
        .of_committee(&committee)
        .from_note(&note)
        .state(move |row, _| {
            row.created_by(Some(admin_id))
                .description(Some("SECRET description".to_owned()))
        })
        .create()
        .await?;
    let shared_id = shared.id;
    for (order, title, owner) in [(0, "Own part", &person), (1, "SECRET part", &colleague)] {
        Task::factory()
            .titled(title)
            .owned_by(owner)
            .state(move |row, _| {
                row.created_by(Some(admin_id))
                    .parent_id(Some(shared_id))
                    .sort_order(order)
            })
            .create()
            .await?;
    }
    for (kind, id) in [("task", task.id), ("task", shared.id), ("kpi", kpi.id)] {
        create!(Comment {
            entity_type: kind.to_owned(),
            entity_id: id,
            body: "SECRET comment".to_owned(),
            created_by: admin.id,
        })
        .await?;
    }

    let agent = |user: &User| ExecutiveAssistantAgent {
        user_id: user.id,
        user_name: user.name.clone(),
        user_person: None,
        about_user: None,
        runs_workspace: false,
        locale: app::support::locale::Locale::En,
        workspace_name: "Enan".to_owned(),
        assistant_name: None,
        personality: None,
        today: "2026-12-29".to_owned(),
        timezone: "UTC".to_owned(),
        context: None,
        temporary_mode: false,
        spoken: false,
        collector: std::sync::Arc::new(std::sync::Mutex::new(reads::ToolRunCollector::default())),
        provider: laravel::ai::ProviderTarget::from(laravel::config::ai::OpenAi::with_api_key("test-key")),
        model: "gpt-5.4".to_owned(),
        fallback: None,
    };
    let id = |id: laravel::str::Uuid| id.to_string();
    let secret = || Some("SECRET".to_owned());
    let text = || Some("Something".to_owned());
    let read = async |agent: &ExecutiveAssistantAgent| -> laravel::Result<Vec<Value>> {
        Ok(vec![
            reads::home_briefing(agent).await?,
            reads::hybrid_search(agent, "SECRET".to_owned(), Some("keyword".to_owned()), None).await?,
            reads::tasks_list(agent, None, None, None, None, None, None, None, None).await?,
            reads::tasks_list(
                agent,
                None,
                None,
                None,
                None,
                Some(id(committee.id)),
                secret(),
                None,
                None,
            )
            .await?,
            reads::tasks_list(agent, None, None, None, Some(id(colleague.id)), None, None, None, None).await?,
            reads::tasks_get(agent, id(task.id)).await?,
            reads::tasks_get(agent, id(shared.id)).await?,
            reads::notes_list(agent, None, None, None, None, None, None, None, None).await?,
            reads::notes_get(agent, id(note.id)).await?,
            reads::committees_list(agent, Some("all".to_owned()), None, None, None, None).await?,
            reads::committees_get(agent, id(committee.id)).await?,
            reads::decisions_list(agent, Some(id(committee.id)), None, None, None).await?,
            reads::kpis_list(agent, None, None, None, None, None, None, None, None).await?,
            reads::kpis_get(agent, id(kpi.id)).await?,
            reads::people_list(agent, None, None, None, None, None).await?,
            reads::people_get(agent, id(colleague.id)).await?,
            reads::pending_recordings(agent).await?,
        ])
    };

    let mut given = read(&agent(&member)).await?;
    let sara = agent(&member);
    for target in [task.id, shared.id] {
        given.extend([
            writes::propose_update_task(
                &sara,
                id(target),
                text(),
                None,
                None,
                None,
                None,
                None,
                None,
                None,
                None,
            )
            .await?,
            writes::propose_complete_task(&sara, id(target)).await?,
            writes::propose_reopen_task(&sara, id(target)).await?,
            writes::propose_add_comment(&sara, "task".to_owned(), id(target), text()).await?,
            writes::propose_create_subtask(&sara, id(target), text(), None, None, None, None, None, None).await?,
        ]);
    }
    given.extend([
        writes::propose_create_task(
            &sara,
            text(),
            None,
            None,
            None,
            None,
            None,
            None,
            Some(id(committee.id)),
            None,
            None,
        )
        .await?,
        writes::propose_create_task(
            &sara,
            text(),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(id(note.id)),
            None,
        )
        .await?,
        writes::propose_draft_note(&sara, text(), None, None, None, Some(id(committee.id))).await?,
        writes::propose_update_note(&sara, id(note.id), None, None, text()).await?,
        writes::propose_add_kpi_reading(&sara, id(kpi.id), Some("5".to_owned()), None, None, None).await?,
        writes::propose_add_comment(&sara, "kpi".to_owned(), id(kpi.id), text()).await?,
        writes::propose_update_kpi_owner(&sara, id(kpi.id), None, Some(id(person.id))).await?,
        writes::propose_set_kpi_targets(&sara, id(kpi.id), Vec::new(), None).await?,
    ]);

    let staged = sara.collector.lock().expect("collector").snapshot_proposals();
    assert!(staged.is_empty(), "no change to a hidden record is even proposed");
    for answer in &given {
        // The search repeats the words it was asked for.
        let mut answer = answer.clone();
        if let Some(fields) = answer.as_object_mut() {
            fields.remove("query");
        }
        assert!(!answer.to_string().contains("SECRET"), "given to the AI: {answer}");
    }
    assert!(json!(given).to_string().contains("Own part"));

    // The same tools do find them for someone who may see them, and stop for an account that was switched off.
    let everything = json!(read(&agent(&admin)).await?).to_string();
    for name in [
        "committee",
        "note",
        "minutes",
        "kpi",
        "decision",
        "task",
        "description",
        "part",
        "comment",
    ] {
        assert!(everything.contains(&format!("SECRET {name}")), "{name}");
    }
    let mut left = admin.clone();
    laravel::model::update!(left { is_active: false }).await?;
    assert!(!json!(read(&agent(&left)).await?).to_string().contains("SECRET"));

    Ok(())
}

#[laravel::test]
async fn asst_b03_chat_toggle_and_monthly_budget(app: Application) -> laravel::Result<()> {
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

    set_setting(&app, &admin, "ai.assistant_avatar", json!("arch")).await?;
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
        .equals("assistant_avatar", "arch")
        .equals("assistant_name", "نورة");

    let custom_agent = ExecutiveAssistantAgent {
        user_id: member.id,
        user_name: "John".to_owned(),
        user_person: None,
        about_user: None,
        runs_workspace: false,
        locale: app::support::locale::Locale::Ar,
        workspace_name: "Enan".to_owned(),
        assistant_name: Some("نورة".to_owned()),
        personality: Some("Lead with risks first and keep replies crisp.".to_owned()),
        today: "2026-12-29".to_owned(),
        timezone: "UTC".to_owned(),
        context: None,
        temporary_mode: false,
        spoken: false,
        collector: std::sync::Arc::new(std::sync::Mutex::new(
            app::ai::tools::assistant::ToolRunCollector::default(),
        )),
        provider: laravel::ai::ProviderTarget::from(laravel::config::ai::OpenAi::with_api_key("test-key")),
        model: "gpt-5.4".to_owned(),
        fallback: None,
    };
    // ASST-B04: Claude is asked to keep the instructions and tools between messages.
    let options = laravel::ai::Agent::options(&custom_agent);
    assert!(options.cache_instructions && options.cache_tool_definitions);
    let custom_instructions = laravel::ai::Agent::instructions(&custom_agent);
    assert!(custom_instructions.contains("نورة"));
    assert!(custom_instructions.contains("Lead with risks first and keep replies crisp."));
    // ASST-B19: nor the limit to respectful office work.
    assert!(custom_instructions.contains("7. Work only, and always respectful."));
    // ASST-B14: a workspace's own personality does not loosen the answer format.
    assert!(custom_instructions.contains("a Markdown table, never bullets"));
    assert!(custom_instructions.contains("Every reply is short and to the point"));
    assert!(custom_instructions.contains("unless they ask for the full list"));
    assert!(custom_instructions.contains("citation, answer format, and conduct rule above"));
    // ASST-B18: a summary of the day has its own shape.
    assert!(custom_instructions.contains("A summary of their day"));
    // ASST-B17: the wording of Arabic holds under any personality.
    assert!(custom_instructions.contains("فصحى سعودية بسيطة"));
    // ASST-B12: only an administrator answers for everyone's work.
    let everyones = "responsible for all of it";
    assert!(!custom_instructions.contains(everyones));
    let run_by_admin = ExecutiveAssistantAgent {
        runs_workspace: true,
        ..custom_agent
    };
    assert!(laravel::ai::Agent::instructions(&run_by_admin).contains(everyones));

    // Re-enable chat and set a tiny monthly cap.
    set_setting(&app, &admin, "ai.assistant_chat_enabled", json!(true)).await?;
    set_setting(&app, &admin, "ai.assistant_chat_monthly_budget_micros", json!(100)).await?;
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

    // A direct chat reservation refuses with AssistantLimitExceeded.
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
        Err(BudgetRefusal::AssistantLimitExceeded { .. })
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

    // Task owned by scoped_person (so scoped can view it) and theirs to change until the card is staged.
    let admin_only_edit_task = Task::factory()
        .titled("تقرير مجلس الإدارة")
        .owned_by(&scoped_person)
        .state(move |row, _| row.created_by(Some(scoped_id)))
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

    Task::query()
        .filter(Task::id.eq(admin_only_edit_task.id))
        .update()
        .created_by(Some(admin_id))
        .await?;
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

async fn staged(
    app: &Application,
    user: &User,
    calls: Vec<(String, serde_json::Value)>,
) -> laravel::Result<Vec<AssistantProposal>> {
    let thread = assistant_actions::create_thread(user, None, None).await?;
    let _fake = ExecutiveAssistantAgent::fake()
        .script([Reply::calls(calls), Reply::text("تم.")])
        .prevent_stray_prompts();

    app.post(format!("/api/v1/assistant/threads/{}/messages", thread.id))
        .acting_as(user)
        .json(json!({ "message": "نفّذ" }))
        .await
        .assert_ok();

    AssistantProposal::query()
        .filter(AssistantProposal::thread_id.eq(thread.id))
        .order_by(AssistantProposal::position.asc())
        .get()
        .await
}

#[laravel::test]
async fn asst_w01_subtasks_and_kpi_owner_apply_and_undo(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let wajd = Person::factory().named("وجد العمار").assignable().create().await?;
    let parent = Task::factory().titled("مراجعة الميزانية").create().await?;
    let kpi = Kpi::factory().named("هامش الربح").create().await?;

    let proposals = staged(
        &app,
        &admin,
        vec![
            (
                "propose_create_task".to_owned(),
                json!({ "title": "خطة الإطلاق", "subtasks": [
                    { "title": "العرض", "owner_name": "وجد العمار", "due_date": "2027-01-10" },
                    { "title": "الدعوات" },
                    { "title": "القاعة" }
                ] }),
            ),
            (
                "propose_create_subtask".to_owned(),
                json!({ "parent_task_id": parent.id, "title": "جمع الأرقام" }),
            ),
            (
                "propose_update_kpi_owner".to_owned(),
                json!({ "kpi_id": kpi.id, "owner_name": "وجد العمار" }),
            ),
        ],
    )
    .await?;
    assert_eq!(proposals.len(), 3);
    assert_eq!(Task::query().count().await?, 1);

    // The card renames one subtask and drops another; an owner smuggled into the edit is ignored.
    app.post(format!("/api/v1/assistant/proposals/{}/apply", proposals[0].id))
        .acting_as(&admin)
        .json(json!({ "edits": { "subtasks": [
            { "key": "0", "title": "العرض النهائي", "owner_id": null },
            { "key": "2", "title": "القاعة" }
        ] } }))
        .await
        .assert_ok();
    let launch = Task::query()
        .filter(Task::title.eq("خطة الإطلاق"))
        .first_or_fail()
        .await?;
    let lines = Task::query()
        .filter(Task::parent_id.eq(launch.id))
        .order_by(Task::sort_order.asc())
        .get()
        .await?;
    assert_eq!(
        lines.iter().map(|line| line.title.as_str()).collect::<Vec<_>>(),
        ["العرض النهائي", "القاعة"]
    );
    assert_eq!(lines[0].owner_id, Some(wajd.id));

    for proposal in &proposals[1..] {
        app.post(format!("/api/v1/assistant/proposals/{}/apply", proposal.id))
            .acting_as(&admin)
            .json(json!({}))
            .await
            .assert_ok();
    }
    let added = Task::query()
        .filter(Task::parent_id.eq(parent.id))
        .first_or_fail()
        .await?;
    assert_eq!(added.title, "جمع الأرقام");
    assert_eq!(Kpi::find_or_fail(kpi.id).await?.owner_id, Some(wajd.id));

    for proposal in &proposals {
        app.post(format!("/api/v1/assistant/proposals/{}/undo", proposal.id))
            .acting_as(&admin)
            .await
            .assert_ok();
    }
    assert_eq!(Task::query().filter(Task::live()).count().await?, 1);
    assert_eq!(Kpi::find_or_fail(kpi.id).await?.owner_id, None);

    Ok(())
}

#[laravel::test]
async fn asst_w08_kpi_targets_name_exact_periods(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    // Quarterly by default.
    let kpi = Kpi::factory().named("هامش الربح").create().await?;
    let call = |targets: serde_json::Value| {
        (
            "propose_set_kpi_targets".to_owned(),
            json!({ "kpi_id": kpi.id, "targets": targets }),
        )
    };

    // A year, a month, a quarter that does not exist and a period named twice stage nothing.
    let refused = staged(
        &app,
        &admin,
        vec![
            call(json!([{ "period": "2027", "value": "95" }])),
            call(json!([{ "period": "2027-03", "value": "95" }])),
            call(json!([{ "period": "2027-Q5", "value": "95" }])),
            call(json!([{ "period": "2027-Q1", "value": "95" }, { "period": "2027-q1", "value": "96" }])),
            call(json!([{ "period": "2027-Q1", "value": "high" }])),
        ],
    )
    .await?;
    assert!(refused.is_empty());

    let proposals = staged(
        &app,
        &admin,
        vec![
            call(json!([{ "period": "2020-Q4", "value": "90" }, { "period": "2999-Q1", "value": "95" }])),
            call(json!([{ "period": "2999-Q1", "value": "97" }])),
        ],
    )
    .await?;
    let rows = &proposals[0].payload.0["targets"];
    assert_eq!((&rows[0]["ended"], &rows[1]["ended"]), (&json!(true), &json!(false)));
    assert_eq!(KpiTarget::query().count().await?, 0);

    // An edit changes the figure of a staged period, never the period.
    app.post(format!("/api/v1/assistant/proposals/{}/apply", proposals[0].id))
        .acting_as(&admin)
        .json(json!({ "edits": { "targets": [
            { "key": "2999-Q1", "year": 2030, "period": 3, "target_value": "96" },
            { "key": "2031-Q1", "year": 2031, "period": 1, "target_value": "10" }
        ] } }))
        .await
        .assert_ok();
    let saved = KpiTarget::query().filter(KpiTarget::live()).get().await?;
    assert_eq!(saved.len(), 1);
    assert_eq!((saved[0].year, saved[0].period), (2999, 1));
    assert_eq!(saved[0].target_value, laravel::numeric::Decimal::from(96));

    // The second card showed "no target" for a period that has one by now.
    app.post(format!("/api/v1/assistant/proposals/{}/apply", proposals[1].id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_status(409);

    app.post(format!("/api/v1/assistant/proposals/{}/undo", proposals[0].id))
        .acting_as(&admin)
        .await
        .assert_ok();
    assert_eq!(KpiTarget::query().filter(KpiTarget::live()).count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn asst_b11_an_answer_keeps_the_results_it_was_given_with(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let kpi = Kpi::factory().named("هامش الربح").create().await?;
    let today = app::support::tasks::today()?;
    let current = app::support::kpis::Period::of(today, kpi.frequency);
    let target = |value: i64| {
        vec![kpi_actions::TargetChange {
            year: current.year,
            period: current.period,
            target_value: Some(value.into()),
        }]
    };
    kpi_actions::set_targets(&admin, &kpi, target(100)).await?;
    kpi_actions::record_reading(
        &admin,
        &kpi,
        kpi_actions::NewReading {
            reading_date: today,
            value: 88.into(),
            note: None,
            overwrite: false,
        },
    )
    .await?;

    let thread = assistant_actions::create_thread(&admin, None, None).await?;
    let _fake = ExecutiveAssistantAgent::fake()
        .script([
            Reply::call("kpis_get", json!({ "id": kpi.id })),
            Reply::text(format!("[[cite:kpi:{}]] عند 88%.", kpi.id)),
        ])
        .prevent_stray_prompts();
    app.post(format!("/api/v1/assistant/threads/{}/messages", thread.id))
        .acting_as(&admin)
        .json(json!({ "message": "كيف المؤشر؟" }))
        .await
        .assert_ok();

    let answer = async || -> laravel::Result<serde_json::Value> {
        let thread = AssistantThread::find_or_fail(thread.id).await?;
        let detail = assistant_actions::open_thread(&admin, &thread).await?;
        Ok(json!(detail.turns.last()))
    };

    // The same day, with nothing moved, the card says nothing more.
    let fresh = answer().await?;
    assert_eq!(fresh["visuals"][0]["achievement"], 0.88);
    assert!(fresh["visuals"][0]["now"].is_null());
    assert!(fresh["results_note"].is_null());

    // Two months on, the KPI has moved.
    kpi_actions::set_targets(&admin, &kpi, target(80)).await?;
    let mut turn = AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id))
        .order_by(AssistantTurn::created_at.desc())
        .order_by(AssistantTurn::id.desc())
        .first_or_fail()
        .await?;
    let earlier: laravel::time::Timestamp = (laravel::now() - 60.days()).into();
    // The question goes back with its answer, so the order holds.
    AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id))
        .update()
        .created_at(earlier)
        .await?;
    let old = answer().await?;
    assert_eq!(old["visuals"][0]["achievement"], 0.88);
    assert_eq!(old["visuals"][0]["now"]["achievement"], 1.1);
    assert_eq!(old["results_note"]["kind"], "captured");

    // An answer from before figures were kept shows today's, and says so.
    laravel::model::update!(turn {
        meta: laravel::db::Json(json!({}))
    })
    .await?;
    let unsaved = answer().await?;
    assert_eq!(unsaved["visuals"][0]["achievement"], 1.1);
    assert_eq!(unsaved["results_note"]["kind"], "current");

    Ok(())
}

async fn turn_row(thread_id: laravel::str::Uuid, content: &str) -> laravel::Result<()> {
    create!(AssistantTurn {
        thread_id: thread_id,
        role: app::models::AssistantTurnRole::Assistant,
        content: content.to_owned(),
        status: app::models::AssistantTurnStatus::Completed,
        tool_activity: laravel::db::Json(Vec::new()),
        citations: laravel::db::Json(Vec::new()),
        meta: laravel::db::Json(json!({})),
    })
    .await?;

    Ok(())
}

#[laravel::test]
async fn asst_b01_a_long_thread_opens_on_its_newest_turns(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let summary = assistant_actions::create_thread(&user, None, None).await?;
    for number in 1..=203 {
        turn_row(summary.id, &format!("turn {number}")).await?;
        app.travel(1.seconds());
    }

    let thread = AssistantThread::find_or_fail(summary.id).await?;
    let detail = assistant_actions::open_thread(&user, &thread).await?;
    assert_eq!(detail.turns.len(), 200);
    assert_eq!(detail.turns[0].content, "turn 4");
    assert_eq!(detail.turns[199].content, "turn 203");

    Ok(())
}

#[laravel::test]
async fn asst_b01_search_reads_what_the_reader_sees_not_the_link_codes(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let summary = assistant_actions::create_thread(&user, None, None).await?;
    turn_row(
        summary.id,
        "Margin [[cite:kpi:01a2c2e7-abab-78e3-b8ac-e77e2ac0006e]] is steady.",
    )
    .await?;

    assert_eq!(assistant_actions::search_threads(&user, "steady").await?.len(), 1);
    assert!(assistant_actions::search_threads(&user, "cite").await?.is_empty());
    assert!(assistant_actions::search_threads(&user, "01a2c2e7").await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn asst_b01_deleting_forever_also_deletes_the_ai_copy(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let thread = assistant_actions::create_thread(&admin, None, None).await?;

    let copies = async || -> laravel::Result<i64> {
        Ok(laravel::db::query!(
            "SELECT (SELECT COUNT(*) FROM agent_conversations) + (SELECT COUNT(*) FROM agent_conversation_messages)"
        )
        .scalar::<i64>()
        .await?
        .unwrap_or_default())
    };

    let _fake = ExecutiveAssistantAgent::fake().reply("Noted.").prevent_stray_prompts();
    app.post(format!("/api/v1/assistant/threads/{}/messages", thread.id))
        .acting_as(&admin)
        .json(json!({ "message": "Remember this" }))
        .await
        .assert_ok();
    assert_eq!(copies().await?, 0, "an answer makes no second copy");

    // A chat from before has one, and a reply that was stopped never told the thread which is its own.
    let (participant, meta) = (
        admin.id.to_string(),
        json!({ "assistant_thread_id": thread.id }).to_string(),
    );
    laravel::db::query!(
        "INSERT INTO agent_conversations (id, title, participant_type, participant_id, meta, created_at, updated_at)
         VALUES ('old-copy', 'Old', 'users', {participant}, {meta}, NOW(), NOW())"
    )
    .insert()
    .await?;
    assert_eq!(copies().await?, 1);
    app.delete(format!("/api/v1/assistant/threads/{}/trash", thread.id))
        .acting_as(&admin)
        .await
        .assert_no_content();
    assert_eq!(copies().await?, 0);

    Ok(())
}

#[laravel::test]
async fn ai_b04_a_streamed_reply_never_leaves_its_reservation_open(app: Application) -> laravel::Result<()> {
    let reserve = async || -> laravel::Result<budget::BudgetReservation> {
        Ok(budget::reserve(ReservationRequest {
            actor_id: None,
            capability: "assistant_chat".to_owned(),
            source_type: None,
            source_id: None,
            source_revision: None,
            generation: 1,
            provider: "openai".to_owned(),
            model: "gpt-4o-mini".to_owned(),
            destination_kind: "external".to_owned(),
            destination_label: "api.openai.com".to_owned(),
            max_cost_micros: Some(500),
        })
        .await?
        .expect("within the budget"))
    };

    // Ended before the provider answered: nothing is owed.
    let early = reserve().await?;
    StreamHold::new(&early).abandon().await?;
    assert_eq!(AiRun::find_or_fail(early.run_id).await?.status, AiRun::STATUS_CANCELLED);

    // Broken off after: the charge is unknown, so it is held.
    let late = reserve().await?;
    let mut hold = StreamHold::new(&late);
    hold.saw_output = true;
    hold.abandon().await?;
    assert_eq!(AiRun::find_or_fail(late.run_id).await?.status, AiRun::STATUS_UNCERTAIN);

    // Broken off when it is known what was used: only that is held.
    let known = reserve().await?;
    let mut hold = StreamHold::new(&known);
    hold.saw_output = true;
    hold.used_micros = Some(40);
    hold.fail("provider_error").await?;
    assert_eq!(AiRun::find_or_fail(known.run_id).await?.uncertain_micros, 40);

    // Stopped by the reader: the estimate is charged, never more than was reserved, and nothing stays held.
    let stopped = reserve().await?;
    let mut hold = StreamHold::new(&stopped);
    hold.saw_output = true;
    hold.stop(9_000_000, 10, 20).await?;
    let run = AiRun::find_or_fail(stopped.run_id).await?;
    assert_eq!((run.status.as_str(), run.actual_micros), (AiRun::STATUS_FAILED, 500));

    // Lost in a crash: left alone while it may still be running, then held.
    let lost = reserve().await?;
    budget::settle_abandoned().await?;
    assert_eq!(AiRun::find_or_fail(lost.run_id).await?.status, AiRun::STATUS_RESERVED);
    app.travel(61.minutes());
    budget::settle_abandoned().await?;
    assert_eq!(AiRun::find_or_fail(lost.run_id).await?.status, AiRun::STATUS_UNCERTAIN);

    Ok(())
}

#[laravel::test]
async fn asst_w04_a_second_apply_changes_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let mut rows = staged(
        &app,
        &admin,
        vec![("propose_create_task".to_owned(), json!({ "title": "مرة واحدة" }))],
    )
    .await?;
    let first = rows.remove(0);

    // Both clicks read the card while it was still waiting.
    let second = AssistantProposal::find_or_fail(first.id).await?;
    assert!(proposal_actions::apply(&admin, first, None).await?.is_ok());
    assert!(matches!(
        proposal_actions::apply(&admin, second, None).await?,
        Err(proposal_actions::ProposalActionError::AlreadySettled)
    ));
    assert_eq!(Task::query().filter(Task::title.eq("مرة واحدة")).count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn asst_w06_undoing_a_completion_reopens_its_subtasks(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let parent = Task::factory().create().await?;
    let open = Task::factory().subtask_of(&parent).create().await?;
    let (parent_status, open_status) = (parent.status, open.status);

    let rows = staged(
        &app,
        &admin,
        vec![("propose_complete_task".to_owned(), json!({ "task_id": parent.id }))],
    )
    .await?;
    assert_eq!(rows[0].before_snapshot.0["open_subtasks"], 1);

    app.post(format!("/api/v1/assistant/proposals/{}/apply", rows[0].id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_ok();
    assert!(Task::find_or_fail(open.id).await?.status.is_finished());

    app.post(format!("/api/v1/assistant/proposals/{}/undo", rows[0].id))
        .acting_as(&admin)
        .await
        .assert_ok();
    assert_eq!(Task::find_or_fail(parent.id).await?.status, parent_status);
    assert_eq!(Task::find_or_fail(open.id).await?.status, open_status);

    Ok(())
}

#[laravel::test]
async fn asst_w03_a_reading_is_replaced_only_when_the_card_said_so(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let kpi = Kpi::factory().create().await?;
    let today = app::support::tasks::today()?;
    let reading = |date: &str| {
        (
            "propose_add_kpi_reading".to_owned(),
            json!({ "kpi_id": kpi.id, "value": "50", "reading_date": date }),
        )
    };
    let rows = staged(
        &app,
        &admin,
        vec![reading(&today.to_string()), reading("next Tuesday-ish")],
    )
    .await?;

    // Someone records the same day after the card was made.
    kpi_actions::record_reading(
        &admin,
        &kpi,
        kpi_actions::NewReading {
            reading_date: today,
            value: 88.into(),
            note: None,
            overwrite: false,
        },
    )
    .await?;
    app.post(format!("/api/v1/assistant/proposals/{}/apply", rows[0].id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_status(StatusCode::CONFLICT);
    let kept = KpiReading::query()
        .filter(KpiReading::kpi_id.eq(kpi.id))
        .first_or_fail()
        .await?;
    assert_eq!(kept.value, 88.into());

    // A date that cannot be read is asked for, never taken as today.
    assert!(rows[1].payload.0["reading_date"].is_null());
    app.post(format!("/api/v1/assistant/proposals/{}/apply", rows[1].id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_status(StatusCode::UNPROCESSABLE_ENTITY);

    Ok(())
}

#[laravel::test]
async fn asst_w03_text_past_the_limit_blocks_until_it_is_shortened(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let rows = staged(
        &app,
        &admin,
        vec![("propose_create_task".to_owned(), json!({ "title": "م".repeat(501) }))],
    )
    .await?;
    let warning = rows[0]
        .warnings
        .0
        .iter()
        .find(|w| w.code == "too_long")
        .expect("too_long");
    assert_eq!(warning.resolved_value.as_deref(), Some("500"));

    let apply = async |title: String| -> laravel::Result<_> {
        Ok(app
            .post(format!("/api/v1/assistant/proposals/{}/apply", rows[0].id))
            .acting_as(&admin)
            .json(json!({ "edits": { "title": title } }))
            .await)
    };
    apply("م".repeat(501))
        .await?
        .assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    apply("م".repeat(500)).await?.assert_ok();

    Ok(())
}

#[laravel::test]
async fn asst_w07_apply_all_goes_on_past_a_record_that_is_gone(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let gone = Task::factory().create().await?;
    let rows = staged(
        &app,
        &admin,
        vec![
            (
                "propose_update_task".to_owned(),
                json!({ "task_id": gone.id, "title": "عنوان جديد" }),
            ),
            ("propose_create_task".to_owned(), json!({ "title": "التالية" })),
        ],
    )
    .await?;
    gone.delete().await?;

    let done = app
        .post(format!(
            "/api/v1/assistant/turns/{}/proposals/apply-all",
            rows[0].turn_id
        ))
        .acting_as(&admin)
        .json(json!({}))
        .await;
    done.assert_ok();
    assert_eq!(done.json()["proposals"][0]["status"], "failed");
    assert_eq!(done.json()["proposals"][0]["error_code"], "not_found");
    assert_eq!(done.json()["proposals"][1]["status"], "applied");

    Ok(())
}

#[laravel::test]
async fn asst_b04_stopping_saves_what_was_said_and_holds_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let summary = assistant_actions::create_thread(&admin, None, None).await?;

    // Far more pieces than the stream holds unread, so the reply is still being written when the reader leaves.
    let created = json!({ "type": "response.created", "response": { "id": "resp_1", "model": "gpt-4o-mini" } });
    let piece = json!({ "type": "response.output_text.delta", "item_id": "msg_1", "delta": "word " });
    let body = format!("data: {created}\n\n{}", format!("data: {piece}\n\n").repeat(200));
    let _provider = client::fake().with(
        "api.openai.com/*",
        client::response()
            .header("content-type", "text/event-stream")
            .body(body),
    );

    let thread = AssistantThread::find_or_fail(summary.id).await?;
    let reply = assistant_actions::stream_reply(
        admin.clone(),
        Some(thread),
        "Tell me a lot".to_owned(),
        Vec::new(),
        app::support::locale::Locale::En,
    )
    .await?;
    let Ok(stream) = reply else {
        panic!("the reply was refused");
    };
    let mut frames =
        laravel::axum::response::IntoResponse::into_response(laravel::http::IntoResponse::into_response(stream))
            .into_body()
            .into_data_stream();
    let mut seen = String::new();
    while !seen.contains("event: text_delta") {
        let frame = frames.next().await.expect("the reply goes on").expect("a frame");
        seen.push_str(&String::from_utf8_lossy(&frame));
    }
    drop(frames);

    let stopped = async || {
        AssistantTurn::query()
            .filter(AssistantTurn::thread_id.eq(summary.id))
            .filter(AssistantTurn::status.eq(app::models::AssistantTurnStatus::Stopped))
            .first()
            .await
    };
    let mut saved = stopped().await?;
    for _ in 0..100 {
        if saved.is_some() {
            break;
        }
        laravel::task::sleep(20.milliseconds()).await;
        saved = stopped().await?;
    }
    assert!(saved.expect("the partial answer is saved").content.starts_with("word"));

    let run = AiRun::query()
        .filter(AiRun::capability.eq("assistant_chat"))
        .first_or_fail()
        .await?;
    assert_eq!(run.error_code.as_deref(), Some("stopped"));
    assert!(run.actual_micros > 0);
    assert_eq!(budget::monthly_summary().await?.reserved_micros, 0);

    Ok(())
}

#[laravel::test]
async fn asst_w03_a_date_that_cannot_be_read_stages_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let task = Task::factory().create().await?;

    let rows = staged(
        &app,
        &admin,
        vec![
            (
                "propose_create_task".to_owned(),
                json!({ "title": "أ", "due_date": "next Friday" }),
            ),
            (
                "propose_update_task".to_owned(),
                json!({ "task_id": task.id, "title": "ب", "due_date": "next Friday" }),
            ),
            (
                "propose_create_subtask".to_owned(),
                json!({ "parent_task_id": task.id, "title": "ج", "due_date": "next Friday" }),
            ),
            (
                "propose_draft_note".to_owned(),
                json!({ "title": "د", "note_date": "next Friday" }),
            ),
        ],
    )
    .await?;
    assert!(rows.is_empty());

    Ok(())
}

#[laravel::test]
async fn asst_w03_a_reading_moved_to_another_day_is_checked_again(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let kpi = Kpi::factory().create().await?;
    let today = app::support::tasks::today()?;
    let yesterday = today - 1.days();
    kpi_actions::record_reading(
        &admin,
        &kpi,
        kpi_actions::NewReading {
            reading_date: yesterday,
            value: 88.into(),
            note: None,
            overwrite: false,
        },
    )
    .await?;
    let rows = staged(
        &app,
        &admin,
        vec![(
            "propose_add_kpi_reading".to_owned(),
            json!({ "kpi_id": kpi.id, "value": "50", "reading_date": today.to_string() }),
        )],
    )
    .await?;
    let apply = async || {
        app.post(format!("/api/v1/assistant/proposals/{}/apply", rows[0].id))
            .acting_as(&admin)
            .json(json!({ "edits": { "reading_date": yesterday.to_string() } }))
            .await
    };

    // The first Apply shows the reading it would replace, and leaves the card open.
    let asked = apply().await;
    asked.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(asked.json()["proposal"]["status"], "pending");
    assert_eq!(
        asked.json()["proposal"]["warnings"][0]["code"],
        "duplicate_reading_date"
    );

    // The second replaces it.
    apply().await.assert_ok();
    let reading = KpiReading::query()
        .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::live())
        .first_or_fail()
        .await?;
    assert_eq!(reading.value, 50.into());

    Ok(())
}

#[laravel::test]
async fn asst_w04_a_subtask_added_since_makes_a_completion_stale(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let parent = Task::factory().create().await?;
    let rows = staged(
        &app,
        &admin,
        vec![("propose_complete_task".to_owned(), json!({ "task_id": parent.id }))],
    )
    .await?;
    let added = Task::factory().subtask_of(&parent).create().await?;

    app.post(format!("/api/v1/assistant/proposals/{}/apply", rows[0].id))
        .acting_as(&admin)
        .json(json!({}))
        .await
        .assert_status(StatusCode::CONFLICT);
    assert!(!Task::find_or_fail(added.id).await?.status.is_finished());

    Ok(())
}

#[laravel::test]
async fn asst_b04_asking_again_after_a_failure_keeps_one_question(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let thread = assistant_actions::create_thread(&admin, None, None).await?;
    let _provider = client::fake().with("api.openai.com/*", 500);

    for _ in 0..2 {
        app.post(format!("/api/v1/assistant/threads/{}/messages", thread.id))
            .acting_as(&admin)
            .json(json!({ "message": "What is late?" }))
            .await
            .assert_ok()
            .assert_see("event: error");
    }

    let questions = AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id))
        .count()
        .await?;
    assert_eq!(questions, 1);

    Ok(())
}

#[laravel::test]
async fn asst_w02_an_owner_taken_off_the_card_is_no_longer_named(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    Person::factory().named("وجد العمار").assignable().create().await?;
    let rows = staged(
        &app,
        &admin,
        vec![(
            "propose_create_task".to_owned(),
            json!({ "title": "خطة الإطلاق", "owner_name": "وجد العمار" }),
        )],
    )
    .await?;
    assert_eq!(rows[0].payload.0["owner_name"], "وجد العمار");

    let applied = app
        .post(format!("/api/v1/assistant/proposals/{}/apply", rows[0].id))
        .acting_as(&admin)
        .json(json!({ "edits": { "owner_id": null } }))
        .await;
    applied.assert_ok();
    assert!(applied.json()["proposal"]["payload"]["owner_name"].is_null());
    assert_eq!(Task::query().first_or_fail().await?.owner_id, None);

    Ok(())
}

#[laravel::test]
async fn asst_w03_a_committee_that_cannot_be_found_stages_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let audit = Committee::factory().named("Audit").create().await?;
    let task = Task::factory().create().await?;

    let unknown = ["Audit".to_owned(), laravel::str::uuid7().to_string()];
    let calls = unknown.iter().flat_map(|id| {
        [
            ("propose_create_task", json!({ "title": "أ", "committee_id": id })),
            (
                "propose_update_task",
                json!({ "task_id": task.id, "title": "ب", "committee_id": id }),
            ),
            ("propose_draft_note", json!({ "title": "ج", "committee_id": id })),
        ]
    });
    let rows = staged(
        &app,
        &admin,
        calls.map(|(tool, input)| (tool.to_owned(), input)).collect(),
    )
    .await?;
    assert!(rows.is_empty());

    // One that is found is named on the card; one left blank changes nothing.
    let rows = staged(
        &app,
        &admin,
        vec![
            (
                "propose_update_task".to_owned(),
                json!({ "task_id": task.id, "committee_id": audit.id }),
            ),
            (
                "propose_update_task".to_owned(),
                json!({ "task_id": task.id, "title": "ب", "committee_id": "" }),
            ),
        ],
    )
    .await?;
    assert_eq!(rows[0].payload.0["committee_name"], "Audit");
    assert!(rows[1].payload.0.get("committee_id").is_none());

    Ok(())
}

#[laravel::test]
async fn asst_w03_a_value_that_cannot_be_used_stages_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    Person::factory().named("وجد العمار").assignable().create().await?;
    let task = Task::factory().create().await?;
    let kpi = Kpi::factory().create().await?;
    let note = Note::factory().create().await?;
    let nobody = laravel::str::uuid7();
    let calls = |calls: Vec<(&str, Value)>| {
        calls
            .into_iter()
            .map(|(tool, input)| (tool.to_owned(), input))
            .collect()
    };

    let rows = staged(
        &app,
        &admin,
        calls(vec![
            ("propose_update_task", json!({ "task_id": task.id, "owner_id": nobody })),
            ("propose_create_task", json!({ "title": "أ", "owner_id": nobody })),
            (
                "propose_create_subtask",
                json!({ "parent_task_id": task.id, "title": "أ", "owner_id": nobody }),
            ),
            (
                "propose_update_kpi_owner",
                json!({ "kpi_id": kpi.id, "owner_id": nobody }),
            ),
            ("propose_create_task", json!({ "title": "أ", "source_note_id": nobody })),
            (
                "propose_update_task",
                json!({ "task_id": task.id, "title": "ب", "priority": "critical" }),
            ),
            (
                "propose_update_task",
                json!({ "task_id": task.id, "status": "completed" }),
            ),
            ("propose_draft_note", json!({ "title": "ج", "note_type": "standup" })),
            ("propose_update_task", json!({ "task_id": task.id, "owner_name": "" })),
            ("propose_update_note", json!({ "note_id": note.id, "content": " " })),
            (
                "propose_update_task",
                json!({ "task_id": task.id, "title": "", "description": " " }),
            ),
        ]),
    )
    .await?;
    assert!(rows.is_empty());

    // A blank owner is not a change; an id that is nobody's gives way to the name sent with it.
    let rows = staged(
        &app,
        &admin,
        calls(vec![
            (
                "propose_update_task",
                json!({ "task_id": task.id, "priority": "High", "owner_name": "" }),
            ),
            (
                "propose_update_task",
                json!({ "task_id": task.id, "owner_id": nobody, "owner_name": "وجد العمار" }),
            ),
            (
                "propose_update_task",
                json!({ "task_id": task.id, "owner_name": "Nobody Known" }),
            ),
        ]),
    )
    .await?;
    assert_eq!(rows[0].payload.0, json!({ "priority": "high" }));
    assert_eq!(rows[1].payload.0["owner_name"], "وجد العمار");
    // A name that is nobody's is asked about, without offering strangers.
    assert!(rows[2].warnings.0[0].blocking && rows[2].warnings.0[0].candidates.is_empty());

    Ok(())
}

async fn ask(app: &Application, user: &User, thread_id: laravel::str::Uuid, message: &str) -> laravel::Result<()> {
    app.post(format!("/api/v1/assistant/threads/{thread_id}/messages"))
        .acting_as(user)
        .json(json!({ "message": message }))
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn asst_b04_the_ai_is_reminded_of_what_the_reader_saw(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let thread = assistant_actions::create_thread(&admin, None, None).await?;
    let said = async |role, content: &str, status| -> laravel::Result<()> {
        create!(AssistantTurn {
            thread_id: thread.id,
            role: role,
            content: content.to_owned(),
            status: status,
            tool_activity: laravel::db::Json(Vec::new()),
            citations: laravel::db::Json(Vec::new()),
            meta: laravel::db::Json(json!({})),
        })
        .await?;
        app.travel(1.seconds());
        Ok(())
    };
    use app::models::{AssistantTurnRole as Role, AssistantTurnStatus as Status};
    said(Role::User, "What is late?", Status::Completed).await?;
    said(Role::Assistant, "Two tasks are", Status::Stopped).await?;
    said(Role::User, "Which ones?", Status::Completed).await?;
    said(Role::Assistant, "The first is", Status::Failed).await?;

    let fake = ExecutiveAssistantAgent::fake().reply("Both.").prevent_stray_prompts();
    ask(&app, &admin, thread.id, "Which ones?").await?;

    // The stopped answer is remembered; the one that broke off gives way to the new one.
    fake.assert_prompted(|prompt| {
        let sent: Vec<String> = prompt.messages.iter().map(|message| message.text()).collect();
        let sent = sent.join("|");
        prompt.text() == "Which ones?" && sent.contains("What is late?|Two tasks are") && !sent.contains("The first is")
    });
    let turns: Vec<String> = AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id))
        .order_by(AssistantTurn::created_at.asc())
        .pluck(AssistantTurn::content)
        .await?;
    assert_eq!(turns, ["What is late?", "Two tasks are", "Which ones?", "Both."]);

    Ok(())
}

#[laravel::test]
async fn asst_b05_a_filter_that_cannot_be_read_reads_nothing(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let task = Task::factory().status(TaskStatus::NextAction).create().await?;
    let thread = assistant_actions::create_thread(&admin, None, None).await?;
    let activity = async || -> laravel::Result<usize> {
        Ok(AssistantTurn::query()
            .filter(AssistantTurn::thread_id.eq(thread.id))
            .order_by(AssistantTurn::created_at.desc())
            .order_by(AssistantTurn::id.desc())
            .first_or_fail()
            .await?
            .tool_activity
            .0
            .len())
    };

    let unknown = [
        ("tasks_list", json!({ "view": "late" })),
        ("tasks_list", json!({ "due": "soon" })),
        ("tasks_list", json!({ "committee_id": "Audit" })),
        ("notes_list", json!({ "note_type": "meeting" })),
        ("committees_list", json!({ "scope": "abroad" })),
        ("decisions_list", json!({ "status": "done" })),
        ("kpis_list", json!({ "view": "off_track" })),
        ("people_list", json!({ "view": "staff" })),
        ("hybrid_search", json!({ "query": "budget", "mode": "fuzzy" })),
    ];
    let fake = ExecutiveAssistantAgent::fake()
        .script([
            Reply::calls(unknown.map(|(tool, input)| (tool.to_owned(), input)).to_vec()),
            Reply::text("Which list?"),
        ])
        .prevent_stray_prompts();
    ask(&app, &admin, thread.id, "What is late?").await?;
    assert_eq!(activity().await?, 0);
    drop(fake);
    app.travel(1.seconds());

    // No view at all is every open task, whatever list the reader's own page opens on.
    let _fake = ExecutiveAssistantAgent::fake()
        .script([
            Reply::call("tasks_list", json!({ "view": " " })),
            Reply::text(format!("[[cite:task:{}]]", task.id)),
        ])
        .prevent_stray_prompts();
    ask(&app, &admin, thread.id, "And in all?").await?;
    let turn = AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id))
        .order_by(AssistantTurn::created_at.desc())
        .order_by(AssistantTurn::id.desc())
        .first_or_fail()
        .await?;
    assert_eq!(turn.citations.0.len(), 1);

    Ok(())
}

#[laravel::test]
async fn asst_b04_a_tool_the_ai_made_up_does_not_break_the_reply(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let thread = assistant_actions::create_thread(&admin, None, None).await?;

    let _fake = ExecutiveAssistantAgent::fake()
        .script([
            Reply::call("calendar_list", json!({})),
            Reply::text("There is no calendar here."),
        ])
        .prevent_stray_prompts();
    ask(&app, &admin, thread.id, "What is on my calendar?").await?;

    let answer = AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id) & AssistantTurn::role.eq(AssistantTurnRole::Assistant))
        .first_or_fail()
        .await?;
    assert_eq!(answer.status, AssistantTurnStatus::Completed);
    assert_eq!(answer.content, "There is no calendar here.");

    Ok(())
}

#[laravel::test]
async fn asst_b09_a_refused_first_question_leaves_no_empty_chat(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let start = async || {
        app.post("/api/v1/assistant/threads")
            .acting_as(&admin)
            .json(json!({}))
            .await
    };

    // ASST-B03: the amount the settings page names is the lowest limit that lets a reply through.
    let cost = app::actions::assistant::reply_cost(&admin).await?.unwrap();
    app.get("/admin/assistant")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("reply_cost_micros", cost);
    set_setting(&app, &admin, "ai.assistant_chat_monthly_budget_micros", json!(cost)).await?;
    assert!(app::actions::assistant::refusal(&admin).await?.is_none());
    set_setting(&app, &admin, "ai.assistant_chat_monthly_budget_micros", json!(cost - 1)).await?;
    start().await.assert_status(StatusCode::TOO_MANY_REQUESTS);
    set_setting(&app, &admin, "ai.assistant_chat_monthly_budget_micros", Value::Null).await?;
    set_setting(&app, &admin, "ai.local_only", json!(true)).await?;
    start().await.assert_status(StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(AssistantThread::query().count().await?, 0);

    set_setting(&app, &admin, "ai.local_only", json!(false)).await?;
    start().await.assert_successful();
    assert_eq!(AssistantThread::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn asst_w03_a_card_that_could_not_be_applied_is_not_staged(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let member = User::factory().scoped().create().await?;
    let person = create!(Person::factory() { full_name: "Noura", user_id: member.id }).await?;
    let admin_id = admin.id;
    let person_id = person.id;
    let member_id = member.id;

    // The member sees the parent only through the subtask they own.
    let parent = Task::factory()
        .state(move |row, _| row.created_by(Some(admin_id)))
        .create()
        .await?;
    let parent_id = parent.id;
    let own = Task::factory()
        .state(move |row, _| {
            row.created_by(Some(admin_id))
                .owner_id(Some(person_id))
                .parent_id(Some(parent_id))
        })
        .create()
        .await?;
    let shared = create!(Note::factory() { title: "Shared", created_by: admin.id }).await?;
    shared.people().sync([person.id]).await?;
    let closed = Committee::factory()
        .archived()
        .state(move |row, _| row.created_by(Some(member_id)))
        .create()
        .await?;
    let done = Task::factory()
        .completed()
        .state(move |row, _| row.created_by(Some(member_id)))
        .create()
        .await?;

    let closed_task = Task::factory()
        .status(TaskStatus::Closed)
        .state(move |row, _| row.created_by(Some(member_id)).closed_at(Some(laravel::now())))
        .create()
        .await?;

    let refused = [
        ("propose_update_task", json!({ "task_id": own.id, "title": "New" })),
        ("propose_complete_task", json!({ "task_id": parent.id })),
        (
            "propose_add_comment",
            json!({ "entity_type": "task", "entity_id": parent.id, "body": "Hi" }),
        ),
        ("propose_update_task", json!({ "task_id": done.id, "title": "New" })),
        ("propose_complete_task", json!({ "task_id": done.id })),
        ("propose_reopen_task", json!({ "task_id": own.id })),
        ("propose_reopen_task", json!({ "task_id": closed_task.id })),
        (
            "propose_create_task",
            json!({ "title": "New", "source_note_id": shared.id }),
        ),
        (
            "propose_create_task",
            json!({ "title": "New", "committee_id": closed.id }),
        ),
        (
            "propose_update_note",
            json!({ "note_id": shared.id, "title": "Renamed" }),
        ),
    ];
    let calls = refused
        .into_iter()
        .map(|(tool, input)| (tool.to_owned(), input))
        .collect();
    assert!(staged(&app, &member, calls).await?.is_empty());

    // What the member may do is still offered. A blank title is not a change.
    let calls = vec![
        ("propose_complete_task".to_owned(), json!({ "task_id": own.id })),
        ("propose_reopen_task".to_owned(), json!({ "task_id": done.id })),
        (
            "propose_update_task".to_owned(),
            json!({ "task_id": own.id, "title": " " }),
        ),
    ];
    assert_eq!(staged(&app, &member, calls).await?.len(), 2);

    Ok(())
}

#[laravel::test]
async fn asst_w01_a_participant_writes_in_a_note_without_renaming_it(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let member = User::factory().scoped().create().await?;
    let person = create!(Person::factory() { full_name: "Noura", user_id: member.id }).await?;
    let note = create!(Note::factory() {
        title: "Shared",
        content: "First @Noura",
        created_by: admin.id,
    })
    .await?;
    note.people().sync([person.id]).await?;

    let rows = staged(
        &app,
        &member,
        vec![(
            "propose_update_note".to_owned(),
            json!({ "note_id": note.id, "content": "Second", "mode": "append" }),
        )],
    )
    .await?;
    assert!(rows[0].payload.0.get("title").is_none());

    let card = format!("/api/v1/assistant/proposals/{}", rows[0].id);
    app.post(format!("{card}/apply"))
        .acting_as(&member)
        .json(json!({}))
        .await
        .assert_ok();
    let saved = Note::find_or_fail(note.id).await?;
    assert_eq!(saved.title, "Shared");
    assert!(saved.content.unwrap_or_default().contains("Second"));

    app.post(format!("{card}/undo"))
        .acting_as(&member)
        .json(json!({}))
        .await
        .assert_ok();
    assert_eq!(
        Note::find_or_fail(note.id).await?.content.as_deref(),
        Some("First @Noura")
    );

    Ok(())
}

#[laravel::test]
async fn asst_b02_a_card_about_a_hidden_record_shows_nothing_of_it(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let member = User::factory().scoped().create().await?;
    let member_id = member.id;
    let task = Task::factory()
        .titled("Secret merger")
        .state(move |row, _| row.created_by(Some(member_id)))
        .create()
        .await?;
    let rows = staged(
        &app,
        &member,
        vec![(
            "propose_update_task".to_owned(),
            json!({ "task_id": task.id, "description": "Secret figures" }),
        )],
    )
    .await?;
    let read = async || -> laravel::Result<Value> {
        let thread = AssistantThread::find_or_fail(rows[0].thread_id).await?;
        Ok(json!(
            assistant_actions::open_thread(&member, &thread).await?.turns[1].proposals[0]
        ))
    };
    assert_eq!(read().await?["before_snapshot"]["title"], "Secret merger");

    Task::query()
        .filter(Task::id.eq(task.id))
        .update()
        .created_by(Some(admin.id))
        .await?;
    let card = read().await?;
    assert_eq!(card["hidden"], true);
    assert!(!card.to_string().contains("Secret"));

    Ok(())
}

#[laravel::test]
async fn asst_b12_the_ai_is_told_who_it_is_talking_with(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let person = create!(Person::factory() { full_name: "John Smith", user_id: admin.id }).await?;
    let provider = client::fake().with("api.openai.com/*", 500);
    let thread = assistant_actions::create_thread(&admin, None, None).await?;

    ask(&app, &admin, thread.id, "What is late?").await?;
    provider.assert_sent(|request| {
        let sent = String::from_utf8_lossy(request.body());
        sent.contains(&admin.name)
            && sent.contains("John Smith")
            && sent.contains(&person.id.to_string())
            && sent.contains("responsible for all of it")
    });

    Ok(())
}

#[laravel::test]
async fn ai_b13_a_refused_new_chat_tells_the_administrators(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    set_setting(&app, &admin, "ai.monthly_budget_micros", json!(100)).await?;

    for _ in 0..2 {
        app.post("/api/v1/assistant/threads")
            .acting_as(&admin)
            .json(json!({}))
            .await
            .assert_status(StatusCode::TOO_MANY_REQUESTS);
    }
    let lines = app::models::Notification::query()
        .filter(app::models::Notification::kind.eq(app::models::NotificationKind::AiBudgetReached))
        .count()
        .await?;
    assert_eq!(lines, 1);

    Ok(())
}

#[laravel::test]
async fn asst_b13_the_ai_reads_what_the_member_says_of_themselves(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let other = User::factory().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    let save = async |text: String| {
        app.put("/account/preferences")
            .from("/")
            .acting_as(&admin)
            .json(json!({ "key": "user.about_me", "value": text }))
            .await
    };
    let told = async |user: &User, about: &str| -> laravel::Result<bool> {
        let provider = client::fake().with("api.openai.com/*", 500);
        let thread = assistant_actions::create_thread(user, None, None).await?;
        ask(&app, user, thread.id, "What is late?").await?;
        let found = std::cell::Cell::new(false);
        provider.assert_sent(|request| {
            found.set(found.get() || String::from_utf8_lossy(request.body()).contains(about));
            true
        });
        Ok(found.get())
    };

    save("م".repeat(301)).await.assert_invalid(&["value"]);
    save("م".repeat(300)).await.assert_redirect_back_without_errors();
    save("I run operations.".to_owned())
        .await
        .assert_redirect_back_without_errors();
    app.get("/admin/assistant")
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("about_me", "I run operations.")
        .equals("my_name", admin.name.as_str());
    assert!(told(&admin, "I run operations.").await?);
    assert!(!told(&other, "I run operations.").await?);

    // No longer an administrator, they could not see or change it, so it is not sent.
    let role = async |role| {
        User::query().filter(User::id.eq(admin.id)).update().role(role).await?;
        User::find_or_fail(admin.id).await
    };
    let demoted = role(app::models::Role::Member).await?;
    assert!(!told(&demoted, "I run operations.").await?);
    role(app::models::Role::Admin).await?;

    // Emptied, it is gone from the next message on.
    save(" ".to_owned()).await.assert_redirect_back_without_errors();
    assert!(!told(&admin, "say about themselves").await?);

    Ok(())
}

#[laravel::test]
async fn asst_b16_the_floating_button_is_each_members_own_choice(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;

    app.get("/api/v1/assistant/panel")
        .acting_as(&member)
        .await
        .assert_forbidden();
    enable_assistant_chat_with_provider(&app, &admin).await?;

    let panel: Value = app
        .get("/api/v1/assistant/panel")
        .acting_as(&member)
        .await
        .assert_ok()
        .json();
    assert!(panel["messages"]["assistant"]["composerPlaceholder"].is_string());
    assert!(panel["assignees"].is_array() && panel["today"].is_string());

    let shown = async |user: &User, expected: bool| {
        app.get("/")
            .acting_as(user)
            .await
            .assert_inertia()
            .equals("assistant_button", expected);
    };
    let choose = async |value: &str| {
        app.put("/account/preferences")
            .from("/")
            .acting_as(&member)
            .json(json!({ "key": "user.assistant_button", "value": value }))
            .await
    };

    shown(&member, true).await;
    choose("sometimes").await.assert_invalid(&["value"]);
    choose("hidden").await.assert_redirect_back_without_errors();
    shown(&member, false).await;
    shown(&admin, true).await;
    choose("shown").await.assert_redirect_back_without_errors();
    shown(&member, true).await;

    Ok(())
}

#[laravel::test]
async fn asst_c01_calls_have_a_switch_and_a_limit_of_their_own(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_assistant_chat_with_provider(&app, &admin).await?;
    assert!(!assistant_actions::call_enabled_for(&admin).await?);

    set_setting(&app, &admin, "ai.assistant_call_enabled", json!(true)).await?;
    assert!(assistant_actions::call_enabled_for(&admin).await?);
    for (key, blocked, open) in [
        ("ai.local_only", true, false),
        ("ai.assistant_chat_enabled", false, true),
        ("ai.enabled", false, true),
    ] {
        set_setting(&app, &admin, key, json!(blocked)).await?;
        assert!(!assistant_actions::call_enabled_for(&admin).await?, "{key}");
        set_setting(&app, &admin, key, json!(open)).await?;
    }

    set_setting(&app, &admin, "ai.assistant_call_monthly_budget_micros", json!(1_000)).await?;
    let reserve = async |capability: &str, cost: u64| {
        budget::reserve(ReservationRequest {
            actor_id: Some(admin.id),
            capability: capability.to_owned(),
            source_type: None,
            source_id: None,
            source_revision: None,
            generation: 1,
            provider: "openai".to_owned(),
            model: "gpt-live-1.2".to_owned(),
            destination_kind: "external".to_owned(),
            destination_label: "api.openai.com".to_owned(),
            max_cost_micros: Some(cost),
        })
        .await
    };
    // What the chat spends does not count against calls, nor the other way round.
    assert!(reserve("assistant_chat", 5_000).await?.is_ok());
    assert!(reserve("assistant_call", 600).await?.is_ok());
    assert!(matches!(
        reserve("assistant_call", 600).await?,
        Err(BudgetRefusal::AssistantLimitExceeded {
            capability,
            committed_micros: 600,
            ..
        }) if capability == "assistant_call"
    ));
    let usage = budget::monthly_summary().await?;
    assert_eq!(usage.assistant_call.reserved_micros, 600);
    assert_eq!(usage.assistant_chat.reserved_micros, 5_000);

    Ok(())
}
