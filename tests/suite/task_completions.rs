use app::http::handlers::{home, sessions, task_completions, task_reopenings, tasks};
use app::models::{Task, TaskCompletionItem, TaskStatus, User};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const OP: &str = "0195c1f0-0000-7000-8000-000000000003";

async fn reloaded(task: &Task) -> laravel::Result<Task> {
    Task::query().filter(Task::id.eq(task.id)).first_or_fail().await
}

#[laravel::test]
async fn a_guest_cannot_complete_or_reopen_a_task(app: Application) -> laravel::Result<()> {
    let task = Task::factory().create().await?;
    let done = Task::factory().completed().create().await?;

    app.post(route!(task_completions::store, &task)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(route!(task_completions::destroy, &task)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(task_reopenings::store, &done)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(reloaded(&task).await?.status, TaskStatus::Inbox);
    assert_eq!(reloaded(&done).await?.status, TaskStatus::Completed);

    Ok(())
}

#[laravel::test]
async fn completing_names_a_revision_and_an_operation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;

    app.post(route!(task_completions::store, &task)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("force", "false")])
        .await
        .assert_redirect_back_with_errors(&["revision", "op"]);

    Ok(())
}

#[laravel::test]
async fn tasks_b02a_completing_sets_the_status_and_the_time(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().status(TaskStatus::WaitingOn).create().await?;

    app.post(route!(task_completions::store, &task)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    let task = reloaded(&task).await?;

    assert_eq!(task.status, TaskStatus::Completed);
    assert!(task.completed_at.is_some());
    assert_eq!(task.revision, 2);

    Ok(())
}

#[laravel::test]
async fn tasks_b02a_completing_a_completed_task_or_a_stale_one_is_a_conflict(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let done = Task::factory().completed().create().await?;
    let open = Task::factory().create().await?;

    for (task, revision) in [(&done, 1), (&open, 7)] {
        app.post(route!(task_completions::store, task)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .form([("revision", revision.to_string()), ("op", OP.to_owned())])
            .await
            .assert_redirect_back_with_errors(&["revision"]);
    }

    assert_eq!(reloaded(&open).await?.status, TaskStatus::Inbox);

    Ok(())
}

#[laravel::test]
async fn tasks_a03_open_subtasks_refuse_the_completion_until_it_is_forced(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let waiting = Task::factory()
        .subtask_of(&parent)
        .status(TaskStatus::WaitingOn)
        .create()
        .await?;
    let someday = Task::factory()
        .subtask_of(&parent)
        .status(TaskStatus::Someday)
        .create()
        .await?;
    let finished = Task::factory().subtask_of(&parent).completed().create().await?;

    app.post(route!(task_completions::store, &parent)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("revision", "1"), ("op", OP)])
        .await
        .assert_redirect_back_with_errors(&["subtasks"])
        .assert_session_has("inertia.flash_data.open_subtasks", 2);

    assert_eq!(reloaded(&parent).await?.status, TaskStatus::Inbox);

    app.post(route!(task_completions::store, &parent)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "op": OP, "force": true}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    for task in [&parent, &waiting, &someday] {
        assert_eq!(reloaded(task).await?.status, TaskStatus::Completed);
    }
    assert_eq!(reloaded(&finished).await?.revision, 1);
    assert_eq!(TaskCompletionItem::query().count().await?, 3);

    Ok(())
}

#[laravel::test]
async fn tasks_b02b_undo_restores_each_row_to_the_status_it_held(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().status(TaskStatus::Someday).create().await?;
    let child = Task::factory()
        .subtask_of(&parent)
        .status(TaskStatus::WaitingOn)
        .create()
        .await?;

    app.post(route!(task_completions::store, &parent)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "op": OP, "force": true}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    for _ in 0..2 {
        app.delete(route!(task_completions::destroy, &parent)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .json(json!({"op": OP}))
            .await
            .assert_redirect_to(route!(tasks::index)?);
    }

    let parent = reloaded(&parent).await?;
    let child = reloaded(&child).await?;

    assert_eq!(
        (parent.status, parent.completed_at, parent.revision),
        (TaskStatus::Someday, None, 3)
    );
    assert_eq!(
        (child.status, child.completed_at, child.revision),
        (TaskStatus::WaitingOn, None, 3)
    );

    Ok(())
}

#[laravel::test]
async fn tasks_b02b_undo_is_refused_once_a_row_has_changed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let child = Task::factory().subtask_of(&parent).create().await?;

    app.post(route!(task_completions::store, &parent)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "op": OP, "force": true}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    app.post(route!(task_reopenings::store, &child)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 2}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    app.delete(route!(task_completions::destroy, &parent)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("op", OP)])
        .await
        .assert_redirect_back_with_errors(&["revision"]);

    assert_eq!(reloaded(&parent).await?.status, TaskStatus::Completed);

    Ok(())
}

#[laravel::test]
async fn tasks_b02b_reopen_lands_on_next_action(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let done = Task::factory().completed().create().await?;
    let open = Task::factory().create().await?;

    app.post(route!(task_reopenings::store, &done)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1}))
        .await
        .assert_redirect_to(route!(tasks::index)?);

    let done = reloaded(&done).await?;

    assert_eq!((done.status, done.completed_at), (TaskStatus::NextAction, None));

    app.post(route!(task_reopenings::store, &open)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("revision", "1")])
        .await
        .assert_redirect_back_with_errors(&["revision"]);

    Ok(())
}

#[laravel::test]
async fn tasks_b17_every_page_carries_the_number_of_overdue_top_level_tasks(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let late = laravel::time::today().saturating_sub(2.days());
    let parent = Task::factory().due(late).create().await?;

    Task::factory().subtask_of(&parent).due(late).create().await?;
    Task::factory().completed().due(late).create().await?;
    Task::factory().trashed().due(late).create().await?;
    Task::factory().due(late.saturating_add(9.days())).create().await?;
    Task::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("nav.overdue", 1);

    Ok(())
}
