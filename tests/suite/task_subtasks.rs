use app::http::handlers::{
    sessions, task_deletions, task_groups, task_promotions, task_restorations, task_subtask_orders, tasks,
};
use app::models::{Task, TaskStatus, User};
use laravel::model::create;
use laravel::str::Uuid;
use laravel::testing::prelude::*;

const OP: &str = "0195c1f0-0000-7000-8000-000000000004";

async fn reloaded(task: &Task) -> laravel::Result<Task> {
    Task::query().filter(Task::id.eq(task.id)).first_or_fail().await
}

async fn checklist(parent: &Task) -> laravel::Result<Vec<Task>> {
    Task::query()
        .filter(Task::parent_id.eq(parent.id) & Task::live())
        .order_by(Task::sort_order)
        .get()
        .await
}

#[laravel::test]
async fn a_guest_cannot_change_a_checklist(app: Application) -> laravel::Result<()> {
    let parent = Task::factory().create().await?;
    let subtask = Task::factory().subtask_of(&parent).create().await?;

    app.post(route!(task_promotions::store, &subtask)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.put(route!(task_subtask_orders::update, &parent)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(task_groups::store)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(reloaded(&subtask).await?.parent_id, Some(parent.id));

    Ok(())
}

#[laravel::test]
async fn tasks_b08_a_subtask_joins_the_end_of_its_parents_checklist(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let record = format!("{}?view=all&panel={}", route!(tasks::index)?, parent.id);

    for title in ["Book the room", "Send the agenda"] {
        app.post(route!(tasks::store)?)
            .acting_as(&user)
            .from(&record)
            .json(json!({"title": title, "parent_id": parent.id}))
            .await
            .assert_redirect_to(&record);
    }

    let subtasks = checklist(&parent).await?;

    assert_eq!(subtasks.len(), 2);
    assert_eq!(subtasks[0].title, "Book the room");
    assert_eq!(subtasks[1].sort_order, subtasks[0].sort_order + 1);
    assert_eq!(subtasks[1].status, TaskStatus::Inbox);

    app.get(&record)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.subtasks", 2)
        .equals("detail.subtasks.1.title", "Send the agenda")
        .equals("tasks.data.0.subtasks.total", 2)
        .equals("tasks.data.0.subtasks.done", 0)
        .has_count("tasks.data", 1)
        .equals("counts.all", 1);

    Ok(())
}

#[laravel::test]
async fn tasks_i01_a_subtask_or_a_trashed_task_takes_no_subtasks(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let subtask = Task::factory().subtask_of(&parent).create().await?;
    let trashed = Task::factory().trashed().create().await?;

    for refused in [&subtask, &trashed] {
        app.post(route!(tasks::store)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .form([("title", "Too deep".to_owned()), ("parent_id", refused.id.to_string())])
            .await
            .assert_redirect_back_with_errors(&["parent_id"]);
    }

    assert_eq!(Task::query().count().await?, 3);

    Ok(())
}

#[laravel::test]
async fn tasks_i01_the_database_refuses_a_second_level(_app: Application) -> laravel::Result<()> {
    let parent = Task::factory().create().await?;
    let subtask = Task::factory().subtask_of(&parent).create().await?;
    let other = Task::factory().create().await?;

    assert!(
        create!(Task {
            title: "Too deep",
            parent_id: subtask.id
        })
        .await
        .is_err()
    );
    assert!(
        Task::query()
            .filter(Task::id.eq(parent.id))
            .update()
            .parent_id(other.id)
            .await
            .is_err()
    );

    Ok(())
}

#[laravel::test]
async fn tasks_i04_deleting_a_parent_takes_its_live_subtasks_and_restore_brings_back_those(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let first = Task::factory().subtask_of(&parent).create().await?;
    let second = Task::factory().subtask_of(&parent).create().await?;
    let earlier = Task::factory().subtask_of(&parent).trashed().create().await?;

    app.delete(route!(tasks::destroy, &parent)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    for gone in [&parent, &first, &second] {
        assert_eq!(
            reloaded(gone).await?.deleted_op_id.map(|op| op.to_string()),
            Some(OP.to_owned())
        );
    }
    assert_ne!(
        reloaded(&earlier).await?.deleted_op_id.map(|op| op.to_string()),
        Some(OP.to_owned())
    );

    app.get(format!("{}?view=trash&panel={}", route!(tasks::index)?, parent.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.subtasks", 2)
        .has_count("detail.deleted_subtasks", 0);

    app.post(route!(task_restorations::store, &parent)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 2, "op": OP}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    assert!(reloaded(&parent).await?.deleted_at.is_none());
    assert_eq!(checklist(&parent).await?.len(), 2);
    assert!(reloaded(&earlier).await?.deleted_at.is_some());

    Ok(())
}

#[laravel::test]
async fn tasks_i04_a_bulk_delete_takes_subtasks_and_its_undo_returns_them(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let subtask = Task::factory().subtask_of(&parent).create().await?;
    let other = Task::factory().create().await?;

    app.post(route!(task_deletions::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"op": OP, "ids": [parent.id, other.id]}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    assert!(reloaded(&subtask).await?.deleted_at.is_some());

    app.delete(route!(task_deletions::destroy, OP.parse::<Uuid>()?)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .await
        .assert_redirect_to(route!(tasks::index)?);

    assert_eq!(Task::query().filter(Task::live()).count().await?, 3);

    Ok(())
}

#[laravel::test]
async fn tasks_i05_a_subtask_restored_alone_goes_to_the_end_and_never_under_a_trashed_parent(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let subtask = Task::factory().subtask_of(&parent).create().await?;

    app.delete(route!(tasks::destroy, &subtask)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    let taker = create!(Task {
        title: "Took its place",
        parent_id: parent.id,
        sort_order: subtask.sort_order,
    })
    .await?;

    app.get(format!("{}?panel={}", route!(tasks::index)?, parent.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.subtasks", 1)
        .has_count("detail.deleted_subtasks", 1);

    app.delete(route!(task_deletions::destroy, OP.parse::<Uuid>()?)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .await
        .assert_redirect_to(route!(tasks::index)?);

    let order = checklist(&parent).await?;

    assert_eq!(
        order.iter().map(|task| task.id).collect::<Vec<_>>(),
        [taker.id, subtask.id]
    );

    let other_op = "0195c1f0-0000-7000-8000-000000000005";

    app.delete(route!(tasks::destroy, &subtask)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 3, "op": other_op}))
        .await
        .assert_redirect_to(route!(tasks::index)?);
    app.delete(route!(tasks::destroy, &parent)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    app.post(route!(task_restorations::store, &subtask)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("revision", "4"), ("op", other_op)])
        .await
        .assert_redirect_back_with_errors(&["status"]);

    assert!(reloaded(&subtask).await?.deleted_at.is_some());

    Ok(())
}

#[laravel::test]
async fn tasks_b08_making_a_subtask_a_task_puts_it_in_the_list(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let subtask = Task::factory().subtask_of(&parent).create().await?;

    app.post(route!(task_promotions::store, &subtask)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    let promoted = reloaded(&subtask).await?;

    assert_eq!(promoted.parent_id, None);
    assert_eq!(promoted.revision, 2);

    for (task, revision) in [(&subtask, 1), (&parent, 1)] {
        app.post(route!(task_promotions::store, task)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .form([("revision", revision.to_string())])
            .await
            .assert_redirect_back_with_errors(&["revision"]);
    }

    Ok(())
}

#[laravel::test]
async fn tasks_i05_a_reorder_rewrites_every_position_or_none(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let a = Task::factory().subtask_of(&parent).create().await?;
    let b = Task::factory().subtask_of(&parent).create().await?;
    let c = Task::factory().subtask_of(&parent).create().await?;
    let stranger = Task::factory().create().await?;

    app.put(route!(task_subtask_orders::update, &parent)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"ids": [c.id, a.id, b.id]}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    let order = checklist(&parent).await?;

    assert_eq!(order.iter().map(|task| task.id).collect::<Vec<_>>(), [c.id, a.id, b.id]);
    assert_eq!(order.iter().map(|task| task.sort_order).collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(order[0].revision, 1);

    for ids in [vec![a.id, b.id], vec![a.id, b.id, stranger.id], vec![a.id, a.id, b.id]] {
        app.put(route!(task_subtask_orders::update, &parent)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .json(json!({"ids": ids}))
            .await
            .assert_invalid(&["revision"]);
    }

    let unchanged = checklist(&parent).await?;

    assert_eq!(
        unchanged.iter().map(|task| task.id).collect::<Vec<_>>(),
        [c.id, a.id, b.id]
    );

    Ok(())
}

#[laravel::test]
async fn tasks_b09_grouping_makes_one_parent_with_the_tasks_in_order(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let a = Task::factory().create().await?;
    let b = Task::factory().create().await?;
    let c = Task::factory().create().await?;

    let response = app
        .post(route!(task_groups::store)?)
        .acting_as(&user)
        .json(json!({"title": "Board meeting", "ids": [b.id, c.id, a.id]}))
        .await;

    let parent = Task::query()
        .filter(Task::title.eq("Board meeting"))
        .first_or_fail()
        .await?;

    response.assert_redirect_to(format!("{}?view=all&panel={}", route!(tasks::index)?, parent.id));

    assert_eq!(parent.status, TaskStatus::Inbox);
    assert_eq!(parent.parent_id, None);

    let order = checklist(&parent).await?;

    assert_eq!(order.iter().map(|task| task.id).collect::<Vec<_>>(), [b.id, c.id, a.id]);
    assert_eq!(order[0].revision, 2);

    Ok(())
}

#[laravel::test]
async fn tasks_b09_grouping_refuses_a_parent_or_a_subtask_by_name(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().titled("Has a checklist").create().await?;
    let subtask = Task::factory()
        .titled("Is a subtask")
        .subtask_of(&parent)
        .create()
        .await?;
    let plain = Task::factory().create().await?;

    for (ids, title) in [
        ([parent.id, plain.id], "Has a checklist"),
        ([subtask.id, plain.id], "Is a subtask"),
    ] {
        app.post(route!(task_groups::store)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .json(json!({"title": "Board meeting", "ids": ids}))
            .await
            .assert_invalid(&["ids"])
            .assert_session_has("inertia.flash_data.refused", [title]);
    }

    assert_eq!(Task::query().count().await?, 3);
    assert_eq!(reloaded(&plain).await?.parent_id, None);

    app.post(route!(task_groups::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"title": "Board meeting", "ids": [plain.id]}))
        .await
        .assert_invalid(&["ids"]);

    Ok(())
}

#[laravel::test]
async fn tasks_b09_grouping_refuses_a_task_with_a_trashed_subtask(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().titled("Has trashed subtask").create().await?;
    let subtask = Task::factory().subtask_of(&parent).create().await?;
    let plain = Task::factory().create().await?;

    app.delete(route!(tasks::destroy, &subtask)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    app.post(route!(task_groups::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"title": "Board meeting", "ids": [parent.id, plain.id]}))
        .await
        .assert_invalid(&["ids"])
        .assert_session_has("inertia.flash_data.refused", ["Has trashed subtask"]);

    assert_eq!(reloaded(&parent).await?.parent_id, None);
    assert_eq!(reloaded(&plain).await?.parent_id, None);

    Ok(())
}

#[laravel::test]
async fn tasks_i04_skipped_or_refused_restore_writes_no_extra_audit_entry(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let subtask = Task::factory().subtask_of(&parent).create().await?;
    let standalone = Task::factory().create().await?;

    // Delete `subtask` and `standalone` under one bulk op, then trash `parent` separately.
    app.post(route!(task_deletions::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"op": OP, "ids": [subtask.id, standalone.id]}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    let parent_op = "0195c1f0-0000-7000-8000-000000000009";
    app.delete(route!(tasks::destroy, &parent)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "op": parent_op}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    // Undoing the bulk op restores `standalone` and skips `subtask` (trashed parent) without auditing `subtask`.
    app.delete(route!(task_deletions::destroy, OP)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .await
        .assert_redirect_to(route!(tasks::index)?);

    assert!(reloaded(&standalone).await?.deleted_at.is_none());
    assert!(reloaded(&subtask).await?.deleted_at.is_some());

    // Restoring `subtask` directly is refused and rolls back cleanly with no audit entry.
    app.post(route!(task_restorations::store, &subtask)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("revision", "2"), ("op", OP)])
        .await
        .assert_redirect_back_with_errors(&["status"]);

    assert!(reloaded(&subtask).await?.deleted_at.is_some());
    assert_eq!(
        app::models::AuditEntry::query()
            .filter(app::models::AuditEntry::action.eq("task.restored"))
            .count()
            .await?,
        1
    );

    Ok(())
}
