use app::http::handlers::{sessions, task_restorations, tasks};
use app::models::{AuditEntry, Task, TaskPriority, TaskStatus, User};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const OP: &str = "0195c1f0-0000-7000-8000-000000000001";

async fn reloaded(task: &Task) -> laravel::Result<Task> {
    Task::query().filter(Task::id.eq(task.id)).first_or_fail().await
}

async fn audited(task: &Task) -> laravel::Result<Vec<(String, Option<String>)>> {
    let entries = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(task.id))
        .order_by(AuditEntry::created_at)
        .get()
        .await?;

    Ok(entries.into_iter().map(|entry| (entry.action, entry.reason)).collect())
}

#[laravel::test]
async fn a_guest_cannot_change_a_task(app: Application) -> laravel::Result<()> {
    let task = Task::factory().create().await?;

    app.patch(route!(tasks::update, &task)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(route!(tasks::destroy, &task)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(task_restorations::store, &task)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(reloaded(&task).await?.revision, 1);

    Ok(())
}

#[laravel::test]
async fn tasks_b12_a_save_writes_only_the_fields_it_carries(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let today = laravel::time::today();
    let task = Task::factory()
        .titled("Call the bank")
        .due(today)
        .priority(TaskPriority::High)
        .create()
        .await?;

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "title": "  Call the BANK today ", "status": "waiting_on"}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    let saved = reloaded(&task).await?;

    assert_eq!(saved.title, "Call the BANK today");
    assert_eq!(saved.status, TaskStatus::WaitingOn);
    assert_eq!(saved.priority, Some(TaskPriority::High));
    assert_eq!(saved.due_date, Some(today));
    assert_eq!(saved.revision, 2);
    assert_eq!(saved.updated_by, Some(user.id));
    assert_eq!(saved.search_text, "call the bank today\n");
    let mut audit = audited(&task).await?;

    audit.sort();
    assert_eq!(
        audit,
        [
            ("task.status_changed".to_owned(), None),
            ("task.title_changed".to_owned(), None)
        ]
    );

    Ok(())
}

#[laravel::test]
async fn tasks_b19_a_null_clears_the_field(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory()
        .due(laravel::time::today())
        .priority(TaskPriority::High)
        .create()
        .await?;

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "due_date": null, "priority": null, "description": "Ask about the fee"}))
        .await
        .assert_redirect();

    let saved = reloaded(&task).await?;

    assert_eq!(saved.due_date, None);
    assert_eq!(saved.priority, None);
    assert_eq!(saved.description.as_deref(), Some("Ask about the fee"));
    assert!(saved.search_text.ends_with("\nask about the fee"));

    Ok(())
}

#[laravel::test]
async fn tasks_b12_a_stale_revision_is_refused_as_a_conflict(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().titled("Original").create().await?;

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "title": "First"}))
        .await
        .assert_redirect();

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("revision", "1"), ("title", "Second")])
        .await
        .assert_redirect_back_with_errors(&["revision"]);

    let saved = reloaded(&task).await?;

    assert_eq!(saved.title, "First");
    assert_eq!(saved.revision, 2);
    assert_eq!(audited(&task).await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn tasks_b02_completing_is_not_a_plain_save(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("revision", "1"), ("status", "completed")])
        .await
        .assert_redirect_back_with_errors(&["status"]);

    for field in [
        json!({"title": " "}),
        json!({"title": "x".repeat(501)}),
        json!({"status": "done"}),
        json!({}),
    ] {
        let mut body = field;
        if body.as_object().is_some_and(|fields| !fields.is_empty()) {
            body["revision"] = json!(1);
        }

        let status = app
            .patch(route!(tasks::update, &task)?)
            .acting_as(&user)
            .json(body.clone())
            .await
            .status();

        assert!(
            status.is_client_error() || status.is_redirection(),
            "{body} gave {status}"
        );
    }

    let saved = reloaded(&task).await?;

    assert_eq!(saved.status, TaskStatus::Inbox);
    assert_eq!(saved.revision, 1);

    Ok(())
}

#[laravel::test]
async fn tasks_b11_delete_moves_the_task_to_the_trash(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;

    app.delete(route!(tasks::destroy, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "op": OP, "reason": "Entered twice"}))
        .await
        .assert_redirect();

    let deleted = reloaded(&task).await?;

    assert!(deleted.deleted_at.is_some());
    assert_eq!(deleted.deleted_op_id.map(|op| op.to_string()).as_deref(), Some(OP));
    assert_eq!(deleted.revision, 2);
    assert_eq!(
        audited(&task).await?,
        [("task.deleted".to_owned(), Some("Entered twice".to_owned()))]
    );

    app.get(format!("{}?view=all", route!(tasks::index)?))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 0)
        .equals("counts.trash", 1);

    app.get(format!("{}?view=trash&panel={}", route!(tasks::index)?, task.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 1)
        .equals("detail.deleted_op_id", OP)
        .has("detail.deleted_at");

    for revision in [1, 2] {
        app.delete(route!(tasks::destroy, &task)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .form([("revision", revision.to_string()), ("op", OP.to_owned())])
            .await
            .assert_redirect_back_with_errors(&["revision"]);
    }

    Ok(())
}

#[laravel::test]
async fn ep_b36b_undo_restores_by_operation_unless_the_record_changed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().trashed().create().await?;
    let op = task
        .deleted_op_id
        .expect("a trashed task has an operation id")
        .to_string();

    for (revision, operation) in [("1", OP), ("7", op.as_str())] {
        app.post(route!(task_restorations::store, &task)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .form([("revision", revision), ("op", operation)])
            .await
            .assert_redirect_back_with_errors(&["revision"]);
    }

    assert!(reloaded(&task).await?.deleted_at.is_some());

    app.travel(1.seconds());
    app.post(route!(task_restorations::store, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "op": op}))
        .await
        .assert_redirect();

    let restored = reloaded(&task).await?;

    assert_eq!(restored.deleted_at, None);
    assert_eq!(restored.deleted_op_id, None);
    assert_eq!(restored.revision, 2);
    assert_eq!(audited(&task).await?, [("task.restored".to_owned(), None)]);

    Ok(())
}

#[laravel::test]
async fn a_deleted_task_cannot_be_edited(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().trashed().create().await?;

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("revision", "1"), ("title", "Still here")])
        .await
        .assert_redirect_back_with_errors(&["revision"]);

    Ok(())
}

#[laravel::test]
async fn tasks_b02_a_completed_task_is_not_saved_over(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().completed().create().await?;

    for field in [("status", "inbox"), ("title", "Changed")] {
        app.patch(route!(tasks::update, &task)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .form([("revision", "1"), field])
            .await
            .assert_redirect_back_with_errors(&["revision"]);
    }

    let saved = reloaded(&task).await?;

    assert_eq!(saved.status, TaskStatus::Completed);
    assert_eq!(saved.title, task.title);

    Ok(())
}
