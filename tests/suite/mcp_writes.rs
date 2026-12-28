use app::events::{CommentMentioned, NoteMentioned, TaskAssigned};
use app::http::handlers::{account_connections, audit_entries, notes, oauth_consents, oauth_metadata, tasks};
use app::models::{
    AuditEntry, Comment, Committee, Kpi, KpiReading, Note, OAuthClient, OAuthGrant, Person, Task, TaskPriority,
    TaskStatus, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use laravel::{db, event};
use serde_json::{Value, json};

use crate::mcp_sign_in::{call, connect, connect_reading, with_connector};
use crate::mcp_tools::Claude;

const WRITES: [&str; 8] = [
    "tasks_create",
    "tasks_update",
    "tasks_complete",
    "tasks_reopen",
    "notes_create",
    "notes_update",
    "kpi_readings_add",
    "comments_add",
];

fn with_reading_only() -> Application {
    app::testing::configure()
        .with_env("MCP_ENABLED", "true")
        .with_env("MCP_READ_ONLY", "true")
        .with_env("APP_URL", "https://enan.example")
        .create()
}

async fn tools(app: &Application, token: &str) -> Vec<Value> {
    let listed = call(app, token, json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"})).await;

    listed.json()["result"]["tools"].as_array().expect("tools").clone()
}

fn named<'a>(tools: &'a [Value], names: &[&str]) -> Vec<&'a Value> {
    tools
        .iter()
        .filter(|tool| names.contains(&tool["name"].as_str().unwrap()))
        .collect()
}

#[laravel::test(app = with_connector)]
async fn mcp_b18_a_task_is_made_changed_completed_and_reopened(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let claude = Claude::of(&app, &user).await?;
    let owner = create!(Person::factory().named("Tariq") { is_assignable: true }).await?;
    let committee = Committee::factory().named("Audit").create().await?;
    let note = Note::factory().create().await?;

    let made = claude
        .reads(
            "tasks_create",
            json!({
                "title": "Board pack", "description": "Slides", "status": "waiting_on", "priority": "high",
                "due_date": "2026-03-10", "owner_id": owner.id, "committee_id": committee.id, "source_note_id": note.id,
            }),
        )
        .await;
    let task = Task::query().first_or_fail().await?;
    assert_eq!(made, json!({"id": task.id, "revision": task.revision}));
    assert_eq!(
        (task.title.as_str(), task.status),
        ("Board pack", TaskStatus::WaitingOn)
    );
    assert_eq!((task.owner_id, task.committee_id), (Some(owner.id), Some(committee.id)));
    assert_eq!((task.source_note_id, task.created_by), (Some(note.id), Some(user.id)));

    // Only what is given changes, and null clears.
    let changed = claude
        .reads(
            "tasks_update",
            json!({"id": task.id, "revision": task.revision, "title": "Board papers", "due_date": null}),
        )
        .await;
    let task = task.fresh().await?.unwrap();
    assert_eq!(changed["revision"], json!(task.revision));
    assert_eq!((task.title.as_str(), task.due_date), ("Board papers", None));
    assert_eq!(
        (task.priority, task.owner_id),
        (Some(TaskPriority::High), Some(owner.id))
    );

    let subtask = claude
        .reads("tasks_create", json!({"title": "Print", "parent_id": task.id}))
        .await;
    let refusal = claude
        .refusal("tasks_complete", json!({"id": task.id, "revision": task.revision}))
        .await;
    assert_eq!(refusal["code"], "validation");
    assert!(
        refusal["message"].as_str().unwrap().contains("1 of its subtasks"),
        "{refusal}"
    );
    // A stale revision on a task with open subtasks is a conflict, not an open-subtasks refusal.
    assert_eq!(
        claude
            .refusal("tasks_complete", json!({"id": task.id, "revision": task.revision - 1}))
            .await["code"],
        "conflict"
    );
    assert!(task.fresh().await?.unwrap().completed_at.is_none());

    claude.reads("tasks_complete", subtask).await;
    let task = task.fresh().await?.unwrap();
    let done = claude
        .reads("tasks_complete", json!({"id": task.id, "revision": task.revision}))
        .await;
    assert_eq!(task.fresh().await?.unwrap().status, TaskStatus::Completed);

    // The revision an answer gives is the one the next change needs.
    claude.reads("tasks_reopen", done).await;
    assert_eq!(task.fresh().await?.unwrap().status, TaskStatus::NextAction);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b18_notes_readings_and_comments_are_written(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let claude = Claude::of(&app, &user).await?;
    let kpi = Kpi::factory().create().await?;
    let person = Person::factory().create().await?;
    let task = Task::factory().create().await?;

    let made = claude
        .reads(
            "notes_create",
            json!({"title": "Minutes", "content": "First", "note_type": "board_meeting"}),
        )
        .await;
    let note = Note::query().first_or_fail().await?;
    assert_eq!(made, json!({"id": note.id, "revision": note.revision}));
    assert_eq!(note.note_date, laravel::now().date());

    claude
        .reads(
            "notes_update",
            json!({"id": note.id, "revision": note.revision, "content": "First\n\nSecond", "tags": ["board"]}),
        )
        .await;
    let note = note.fresh().await?.unwrap();
    assert_eq!(note.title, "Minutes");
    assert_eq!(note.content.as_deref(), Some("First\n\nSecond"));
    assert_eq!(note.tags.0, ["board"]);

    let reading = json!({"kpi_id": kpi.id, "reading_date": "2026-01-15", "value": 42.5, "note": "Estimate"});
    claude.reads("kpi_readings_add", reading.clone()).await;
    let saved = KpiReading::query().first_or_fail().await?;
    assert_eq!((saved.kpi_id, saved.reading_date), (kpi.id, date(2026, 1, 15)));
    assert_eq!(saved.value.to_string().parse::<f64>().unwrap(), 42.5);
    let refusal = claude.refusal("kpi_readings_add", reading).await;
    assert!(
        refusal["message"].as_str().unwrap().contains("already a reading"),
        "{refusal}"
    );
    let refusal = claude
        .refusal(
            "kpi_readings_add",
            json!({"kpi_id": kpi.id, "reading_date": "0026-01-15", "value": 1}),
        )
        .await;
    assert!(
        refusal["message"].as_str().unwrap().contains("before 1900"),
        "{refusal}"
    );
    assert_eq!(KpiReading::query().count().await?, 1);

    for (kind, id) in [("task", task.id), ("person", person.id), ("kpi", kpi.id)] {
        claude
            .reads(
                "comments_add",
                json!({"entity_type": kind, "entity_id": id, "body": "Noted"}),
            )
            .await;
    }
    assert_eq!(
        Comment::query().filter(Comment::created_by.eq(user.id)).count().await?,
        3
    );

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b18_what_the_pages_refuse_is_refused(app: Application) -> laravel::Result<()> {
    let claude = Claude::of(&app, &User::factory().create().await?).await?;
    let archived = Committee::factory().archived().create().await?;
    let task = Task::factory().create().await?;
    let note = Note::factory().create().await?;
    let kpi = Kpi::factory().create().await?;
    let missing = "0195c1f0-0000-7000-8000-000000000011";
    let long = "x".repeat(501);

    for (tool, arguments, code, about) in [
        ("tasks_create", json!({}), "validation", "title"),
        ("tasks_create", json!({"title": long}), "validation", "title"),
        (
            "tasks_create",
            json!({"title": "A", "status": "completed"}),
            "validation",
            "status",
        ),
        (
            "tasks_create",
            json!({"title": "A", "owner_id": "Tariq"}),
            "validation",
            "UUID",
        ),
        (
            "tasks_create",
            json!({"title": "A", "owner_id": missing}),
            "validation",
            "owner_id",
        ),
        (
            "tasks_create",
            json!({"title": "A", "committee_id": archived.id}),
            "validation",
            "committee_id",
        ),
        (
            "tasks_create",
            json!({"title": "A", "parent_id": missing}),
            "validation",
            "parent_id",
        ),
        (
            "tasks_create",
            json!({"title": "A", "owner": "Tariq"}),
            "validation",
            "owner",
        ),
        (
            "tasks_update",
            json!({"id": task.id, "title": "B"}),
            "validation",
            "revision",
        ),
        (
            "tasks_update",
            json!({"id": task.id, "revision": task.revision, "status": "completed"}),
            "validation",
            "status",
        ),
        (
            "tasks_update",
            json!({"id": task.id, "revision": task.revision, "committee_id": archived.id}),
            "validation",
            "archived",
        ),
        (
            "tasks_update",
            json!({"id": missing, "revision": 1}),
            "not_found",
            "no such record",
        ),
        (
            "tasks_complete",
            json!({"id": missing, "revision": 1}),
            "not_found",
            "no such record",
        ),
        (
            "tasks_reopen",
            json!({"id": task.id, "revision": task.revision}),
            "conflict",
            "Read it again",
        ),
        ("notes_create", json!({"content": "No title"}), "validation", "title"),
        (
            "notes_update",
            json!({"id": note.id, "revision": note.revision, "tags": vec!["a"; 11]}),
            "validation",
            "tags",
        ),
        (
            "notes_update",
            json!({"id": missing, "revision": 1}),
            "not_found",
            "no such record",
        ),
        (
            "kpi_readings_add",
            json!({"kpi_id": kpi.id, "reading_date": "January", "value": 1}),
            "validation",
            "",
        ),
        (
            "kpi_readings_add",
            json!({"kpi_id": kpi.id, "reading_date": "2026-01-15", "value": 1, "overwrite": true}),
            "validation",
            "overwrite",
        ),
        (
            "comments_add",
            json!({"entity_type": "note", "entity_id": note.id, "body": "Hi"}),
            "not_found",
            "",
        ),
        (
            "comments_add",
            json!({"entity_type": "task", "entity_id": task.id, "body": ""}),
            "validation",
            "body",
        ),
    ] {
        let refusal = claude.refusal(tool, arguments.clone()).await;

        assert_eq!(refusal["code"], code, "{tool} {arguments}: {refusal}");
        assert!(
            refusal["message"].as_str().unwrap().contains(about),
            "{tool} {arguments}: {refusal}"
        );
    }
    assert_eq!((Task::query().count().await?, Note::query().count().await?), (1, 1));
    assert_eq!(task.fresh().await?.unwrap().revision, task.revision);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b19_a_change_to_what_has_moved_on_is_a_conflict(app: Application) -> laravel::Result<()> {
    let claude = Claude::of(&app, &User::factory().create().await?).await?;
    let task = Task::factory().create().await?;
    let note = create!(Note::factory() { content: "Kept" }).await?;

    claude
        .reads(
            "tasks_update",
            json!({"id": task.id, "revision": task.revision, "title": "First"}),
        )
        .await;
    claude
        .reads(
            "notes_update",
            json!({"id": note.id, "revision": note.revision, "title": "First"}),
        )
        .await;

    for (tool, arguments) in [
        (
            "tasks_update",
            json!({"id": task.id, "revision": task.revision, "title": "Second"}),
        ),
        ("tasks_complete", json!({"id": task.id, "revision": task.revision})),
        (
            "notes_update",
            json!({"id": note.id, "revision": note.revision, "content": "Lost"}),
        ),
    ] {
        assert_eq!(claude.refusal(tool, arguments).await["code"], "conflict", "{tool}");
    }
    assert_eq!(task.fresh().await?.unwrap().title, "First");
    assert_eq!(note.fresh().await?.unwrap().content.as_deref(), Some("Kept"));

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b19_a_save_right_after_claudes_is_not_taken_for_its_own(app: Application) -> laravel::Result<()> {
    let claude = Claude::of(&app, &User::factory().create().await?).await?;
    let task = Task::factory().create().await?;
    let note = Note::factory().create().await?;
    let unchanged = json!({"id": note.id, "revision": note.revision, "title": note.title});
    assert_eq!(claude.reads("notes_update", unchanged).await["revision"], note.revision);

    // An edit that changes nothing still refuses a stale revision or a trashed note.
    let noura = User::factory().create().await?;
    let read = note.revision;
    app.patch(route!(notes::update, &note)?)
        .acting_as(&noura)
        .json(json!({"revision": read, "content": "Noura's text"}))
        .await
        .assert_status(302);
    assert_eq!(
        claude
            .refusal(
                "notes_update",
                json!({"id": note.id, "revision": read, "title": note.title}),
            )
            .await["code"],
        "conflict"
    );
    let trashed = Note::factory().trashed().create().await?;
    assert_eq!(
        claude
            .refusal(
                "notes_update",
                json!({"id": trashed.id, "revision": trashed.revision, "title": trashed.title}),
            )
            .await["code"],
        "conflict"
    );
    let note = Note::find_or_fail(note.id).await?;
    assert_eq!(note.content.as_deref(), Some("Noura's text"));

    // Someone else's save lands with each of Claude's, before its answer is read.
    db::query!(
        "CREATE FUNCTION saved_again() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN NEW.revision := NEW.revision + 1; RETURN NEW; END $$"
    )
    .statement()
    .await?;
    db::query!("CREATE TRIGGER saved_again BEFORE UPDATE ON tasks FOR EACH ROW EXECUTE FUNCTION saved_again()")
        .statement()
        .await?;
    db::query!("CREATE TRIGGER saved_again BEFORE UPDATE ON notes FOR EACH ROW EXECUTE FUNCTION saved_again()")
        .statement()
        .await?;

    for (tool, id, revision) in [
        ("tasks_update", task.id, task.revision),
        ("notes_update", note.id, note.revision),
    ] {
        let mine = claude
            .reads(tool, json!({"id": id, "revision": revision, "title": "Claude's"}))
            .await;
        assert_eq!(mine["revision"], revision + 1, "{tool}");

        let next = json!({"id": id, "revision": mine["revision"], "title": "Again"});
        assert_eq!(claude.refusal(tool, next).await["code"], "conflict", "{tool}");
    }

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b18_text_is_cleaned_as_a_form_is(app: Application) -> laravel::Result<()> {
    let claude = Claude::of(&app, &User::factory().create().await?).await?;

    let made = claude
        .reads(
            "tasks_create",
            json!({"title": "  Padded  ", "description": " ", "status": null, "priority": null}),
        )
        .await;
    let task = Task::query().first_or_fail().await?;
    assert_eq!((task.title.as_str(), task.description.as_deref()), ("Padded", None));
    assert_eq!(task.status, TaskStatus::Inbox);

    claude
        .reads("tasks_create", json!({"title": "Blank", "status": " "}))
        .await;
    for blank in [json!({"title": "  "}), json!({"title": null}), json!({})] {
        let refusal = claude.refusal("tasks_create", blank).await;
        assert_eq!(refusal["message"], "title: The title field is required.");
    }

    // An edit says which field it cannot read.
    for (field, value) in [
        ("title", json!("  ")),
        ("status", json!(null)),
        ("owner_id", json!("Tariq")),
    ] {
        let refusal = claude
            .refusal(
                "tasks_update",
                json!({"id": made["id"], "revision": made["revision"], field: value}),
            )
            .await;
        assert_eq!(refusal["code"], "validation");
        assert!(refusal["message"].as_str().unwrap().starts_with(field), "{refusal}");
    }

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b17_a_member_of_their_own_records_changes_no_more_than_on_the_web(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let person = create!(Person::factory().named("Noura") { user_id: member.id }).await?;
    let hidden = create!(Task::factory() { created_by: admin.id }).await?;
    let hidden_trashed_task = create!(Task::factory().trashed() { created_by: admin.id }).await?;
    let parent = create!(Task::factory() { created_by: admin.id }).await?;
    let mine = create!(Task::factory() { parent_id: parent.id, owner_id: person.id, created_by: admin.id }).await?;
    let note = create!(Note::factory() { created_by: admin.id }).await?;
    let hidden_trashed_note = create!(Note::factory().trashed() { created_by: admin.id }).await?;
    let shared_note = create!(Note::factory().titled("Shared") {
        created_by: admin.id,
        content: "With @Noura",
    })
    .await?;
    shared_note.people().sync(vec![person.id]).await?;
    let hidden_committee = Committee::factory().named("Secret").create().await?;
    let hidden_archived_committee = Committee::factory().named("Old Secret").archived().create().await?;
    let kpi = Kpi::factory().create().await?;
    let hidden_trashed_kpi = Kpi::factory().trashed().create().await?;
    let missing = "0195c1f0-0000-7000-8000-000000000011";
    let claude = Claude::of(&app, &member).await?;

    for (tool, arguments, code) in [
        (
            "tasks_update",
            json!({"id": hidden.id, "revision": hidden.revision, "title": "Mine"}),
            "not_found",
        ),
        (
            "tasks_complete",
            json!({"id": hidden.id, "revision": hidden.revision}),
            "not_found",
        ),
        (
            "tasks_create",
            json!({"title": "Under it", "parent_id": hidden.id}),
            "not_found",
        ),
        (
            "tasks_create",
            json!({"title": "Under missing", "parent_id": missing}),
            "not_found",
        ),
        (
            "tasks_create",
            json!({"title": "From it", "source_note_id": note.id}),
            "not_found",
        ),
        (
            "tasks_create",
            json!({"title": "From trashed", "source_note_id": hidden_trashed_note.id}),
            "not_found",
        ),
        (
            "tasks_create",
            json!({"title": "From missing", "source_note_id": missing}),
            "not_found",
        ),
        (
            "tasks_create",
            json!({"title": "In hidden", "committee_id": hidden_committee.id}),
            "not_found",
        ),
        (
            "tasks_create",
            json!({"title": "In archived hidden", "committee_id": hidden_archived_committee.id}),
            "not_found",
        ),
        (
            "tasks_create",
            json!({"title": "In missing", "committee_id": missing}),
            "not_found",
        ),
        (
            "notes_create",
            json!({"title": "In hidden", "committee_id": hidden_committee.id}),
            "not_found",
        ),
        (
            "notes_create",
            json!({"title": "In missing", "committee_id": missing}),
            "not_found",
        ),
        (
            "notes_update",
            json!({"id": note.id, "revision": note.revision, "content": "Mine"}),
            "not_found",
        ),
        (
            "kpi_readings_add",
            json!({"kpi_id": kpi.id, "reading_date": "2026-01-15", "value": 1}),
            "not_found",
        ),
        (
            "comments_add",
            json!({"entity_type": "task", "entity_id": hidden.id, "body": "Hi"}),
            "not_found",
        ),
        (
            "comments_add",
            json!({"entity_type": "task", "entity_id": hidden_trashed_task.id, "body": "Hi"}),
            "not_found",
        ),
        (
            "comments_add",
            json!({"entity_type": "kpi", "entity_id": hidden_trashed_kpi.id, "body": "Hi"}),
            "not_found",
        ),
        // They see the parent of their subtask, and may work only on that subtask.
        (
            "tasks_update",
            json!({"id": parent.id, "revision": parent.revision, "title": "Mine"}),
            "forbidden",
        ),
        (
            "tasks_complete",
            json!({"id": parent.id, "revision": parent.revision}),
            "forbidden",
        ),
        (
            "comments_add",
            json!({"entity_type": "task", "entity_id": parent.id, "body": "Hi"}),
            "forbidden",
        ),
        // Mentioned participant may edit a note's content, but not its metadata.
        (
            "notes_update",
            json!({"id": shared_note.id, "revision": shared_note.revision, "title": "Renamed"}),
            "forbidden",
        ),
    ] {
        let refusal = claude.refusal(tool, arguments).await;
        assert_eq!(refusal["code"], code, "{tool}: {refusal}");
    }
    // Mentioned participant can edit content-only on the shared note.
    let updated_shared = claude
        .reads(
            "notes_update",
            json!({"id": shared_note.id, "revision": shared_note.revision, "content": "With @Noura\n\nUpdated"}),
        )
        .await;
    assert_eq!(updated_shared["revision"], shared_note.revision + 1);
    assert_eq!(
        shared_note.fresh().await?.unwrap().content.as_deref(),
        Some("With @Noura\n\nUpdated")
    );
    claude
        .reads("tasks_complete", json!({"id": mine.id, "revision": mine.revision}))
        .await;
    assert_eq!(mine.fresh().await?.unwrap().status, TaskStatus::Completed);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b20_the_member_may_allow_only_reading(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let changing = connect(&user).await?.access_token;
    let reading = Claude {
        app: &app,
        token: connect_reading(&user).await?.access_token,
    };

    let told = tools(&app, &changing).await;
    let writes = named(&told, &WRITES);
    assert_eq!((told.len(), writes.len()), (20, 8));
    assert!(
        writes
            .iter()
            .all(|tool| tool["annotations"]["readOnlyHint"] == json!(false))
    );
    let replacing = named(&told, &["tasks_update", "notes_update"]);
    assert!(
        replacing
            .iter()
            .all(|tool| tool["annotations"]["destructiveHint"] == json!(true))
    );
    assert_eq!(tools(&app, &reading.token).await.len(), 12);

    let refusal = reading.refusal("tasks_create", json!({"title": "No"})).await;
    assert_eq!(refusal["code"], "read_only");
    assert_eq!(Task::query().count().await?, 0);

    // The answer on the consent page is what decides.
    let client = OAuthGrant::query().first_or_fail().await?.client_id;
    let consent = json!({
        "handle": "asked", "client_id": client, "redirect_uri": "https://claude.ai/api/mcp/auth_callback",
        "code_challenge": "x", "scopes": ["enan.read", "enan.write", "offline_access"], "state": null,
    });
    for (decision, scopes) in [
        ("read", vec!["enan.read", "offline_access"]),
        ("allow", vec!["enan.read", "enan.write", "offline_access"]),
    ] {
        app.post(route!(oauth_consents::store)?)
            .acting_as(&user)
            .with_session(json!({"oauth": {"consent": consent}}))
            .form([("handle", "asked"), ("decision", decision)])
            .await
            .assert_status(302);
        let grant = OAuthGrant::query()
            .order_by(OAuthGrant::id.desc())
            .first_or_fail()
            .await?;
        assert_eq!(grant.scopes.0, scopes, "{decision}");
    }

    Ok(())
}

#[laravel::test(app = with_reading_only)]
async fn mcp_b20_the_server_can_allow_only_reading(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let tokens = connect(&user).await?;
    // Allowed before the switch was turned on.
    OAuthGrant::query()
        .update()
        .scopes(laravel::db::Json(vec!["enan.read".to_owned(), "enan.write".to_owned()]))
        .await?;
    let claude = Claude {
        app: &app,
        token: tokens.access_token,
    };

    assert_eq!(tools(&app, &claude.token).await.len(), 12);
    assert_eq!(
        claude.refusal("notes_create", json!({"title": "No"})).await["code"],
        "read_only"
    );
    assert_eq!(Note::query().count().await?, 0);
    app.get(route!(oauth_metadata::show)?)
        .await
        .assert_json_path("scopes_supported", json!(["enan.read", "offline_access"]));
    app.get(route!(account_connections::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("connections.0.writes", false);

    // Consent page under MCP_READ_ONLY omits write scope, and approving a stale session strips enan.write too.
    let client = OAuthClient::query().first_or_fail().await?;
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs([
            ("client_id", client.id.to_string().as_str()),
            ("redirect_uri", "https://claude.ai/api/mcp/auth_callback"),
            ("response_type", "code"),
            ("code_challenge", "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"),
            ("code_challenge_method", "S256"),
            ("scope", "enan.read enan.write offline_access"),
        ])
        .finish();
    app.get(format!("{}?{query}", route!(oauth_consents::show)?))
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("consent.can_write", false);

    let stale_consent = json!({
        "handle": "asked", "client_id": client.id, "redirect_uri": "https://claude.ai/api/mcp/auth_callback",
        "code_challenge": "x", "scopes": ["enan.read", "enan.write", "offline_access"], "state": null,
    });
    app.post(route!(oauth_consents::store)?)
        .acting_as(&user)
        .with_session(json!({"oauth": {"consent": stale_consent}}))
        .form([("handle", "asked"), ("decision", "allow")])
        .await
        .assert_status(302);
    let newest = OAuthGrant::query()
        .order_by(OAuthGrant::id.desc())
        .first_or_fail()
        .await?;
    assert_eq!(newest.scopes.0, ["enan.read", "offline_access"]);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b18_writes_dispatch_domain_events_as_the_pages_do(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let claude = Claude::of(&app, &user).await?;
    let person = create!(Person::factory().named("Tariq") { is_assignable: true }).await?;
    let task = Task::factory().create().await?;
    let events = event::fake();

    claude
        .reads("tasks_create", json!({"title": "Assigned", "owner_id": person.id}))
        .await;
    claude
        .reads("notes_create", json!({"title": "Minutes", "content": "See @Tariq"}))
        .await;
    claude
        .reads(
            "comments_add",
            json!({"entity_type": "task", "entity_id": task.id, "body": "Ping @Tariq"}),
        )
        .await;

    events.assert_dispatched_where::<TaskAssigned>(|ev| ev.owner_id == person.id && ev.actor_id == user.id);
    events.assert_dispatched_where::<NoteMentioned>(|ev| ev.person_ids == [person.id] && ev.actor_id == user.id);
    events.assert_dispatched_where::<CommentMentioned>(|ev| ev.person_ids == [person.id] && ev.actor_id == user.id);

    Ok(())
}

#[laravel::test(app = with_connector)]
async fn mcp_b21_the_audit_log_names_the_app_a_change_came_through(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let claude = Claude::of(&app, &admin).await?;
    let task = Task::factory().create().await?;
    let note = Note::factory().create().await?;
    let kpi = Kpi::factory().create().await?;

    let updated = claude
        .reads(
            "tasks_update",
            json!({"id": task.id, "revision": task.revision, "title": "By Claude"}),
        )
        .await;
    let completed = claude.reads("tasks_complete", updated).await;
    claude.reads("tasks_reopen", completed).await;
    claude
        .reads(
            "notes_update",
            json!({"id": note.id, "revision": note.revision, "title": "Note by Claude"}),
        )
        .await;
    claude
        .reads(
            "kpi_readings_add",
            json!({"kpi_id": kpi.id, "reading_date": "2026-01-15", "value": 10}),
        )
        .await;
    let task = task.fresh().await?.unwrap();
    app.patch(route!(tasks::update, &task)?)
        .acting_as(&admin)
        .form([("revision", task.revision.to_string()), ("title", "By hand".to_owned())])
        .await
        .assert_status(302);

    let entries = AuditEntry::query().order_by(AuditEntry::id.asc()).get().await?;
    let via: Vec<Option<&str>> = entries.iter().map(|entry| entry.via.as_deref()).collect();
    assert_eq!(
        via,
        [
            Some("Claude"),
            Some("Claude"),
            Some("Claude"),
            Some("Claude"),
            Some("Claude"),
            None,
        ]
    );
    assert!(entries.iter().all(|entry| entry.actor_id == Some(admin.id)));

    // The name is the entry's own, so it stays when the connection is gone.
    OAuthGrant::query().delete().await?;
    app.get(route!(audit_entries::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("entries.1.via", "Claude")
        .equals("entries.0.via", Value::Null);

    Ok(())
}
