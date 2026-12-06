use app::http::handlers::{sessions, task_deletions, tasks};
use app::models::{AuditEntry, Task, User};
use laravel::str::Uuid;
use laravel::testing::prelude::*;

const OP: &str = "0195c1f0-0000-7000-8000-000000000002";

async fn reloaded(task: &Task) -> laravel::Result<Task> {
    Task::query().filter(Task::id.eq(task.id)).first_or_fail().await
}

async fn audited(action: &str) -> laravel::Result<u64> {
    AuditEntry::query().filter(AuditEntry::action.eq(action)).count().await
}

fn undo() -> laravel::Result<String> {
    route!(task_deletions::destroy, OP.parse::<Uuid>()?)
}

#[laravel::test]
async fn a_guest_cannot_delete_tasks_in_bulk(app: Application) -> laravel::Result<()> {
    let task = Task::factory().create().await?;

    app.post(route!(task_deletions::store)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(undo()?).await.assert_redirect_to(route!(sessions::create)?);

    assert!(reloaded(&task).await?.deleted_at.is_none());

    Ok(())
}

#[laravel::test]
async fn a_bulk_delete_names_its_tasks(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post(route!(task_deletions::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("op", OP)])
        .await
        .assert_redirect_back_with_errors(&["ids"]);

    Ok(())
}

#[laravel::test]
async fn ep_b21_a_bulk_delete_trashes_the_chosen_tasks_under_one_operation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = Task::factory().create().await?;
    let second = Task::factory().create().await?;
    let kept = Task::factory().create().await?;

    app.post(route!(task_deletions::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"op": OP, "reason": "Duplicates", "ids": [first.id, second.id]}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    for task in [&first, &second] {
        let task = reloaded(task).await?;

        assert!(task.deleted_at.is_some());
        assert_eq!(task.deleted_op_id, Some(OP.parse()?));
        assert_eq!(task.revision, 2);
    }
    assert!(reloaded(&kept).await?.deleted_at.is_none());
    assert_eq!(audited("task.deleted").await?, 2);

    // The same request arriving twice audits nothing more.
    app.post(route!(task_deletions::store)?)
        .acting_as(&user)
        .json(json!({"op": OP, "reason": "Duplicates", "ids": [first.id, second.id]}))
        .await
        .assert_redirect();

    assert_eq!(audited("task.deleted").await?, 2);

    Ok(())
}

#[laravel::test]
async fn ep_b36b_undo_restores_exactly_what_the_operation_removed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = Task::factory().create().await?;
    let second = Task::factory().create().await?;
    let earlier = Task::factory().trashed().create().await?;

    app.post(route!(task_deletions::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"op": OP, "ids": [first.id, second.id, earlier.id]}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    app.delete(undo()?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    for task in [&first, &second] {
        let task = reloaded(task).await?;

        assert!(task.deleted_at.is_none());
        assert_eq!(task.deleted_op_id, None);
        assert_eq!(task.revision, 3);
    }
    assert!(reloaded(&earlier).await?.deleted_at.is_some());
    assert_eq!(audited("task.restored").await?, 2);

    Ok(())
}
