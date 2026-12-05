use app::http::handlers::{sessions, task_completions, tasks};
use app::models::{Task, TaskStatus, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

fn all() -> laravel::Result<String> {
    Ok(format!("{}?view=all", route!(tasks::index)?))
}

fn record(id: &str) -> laravel::Result<String> {
    Ok(format!("{}&panel={id}", all()?))
}

#[laravel::test]
async fn a_guest_is_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    app.get(route!(tasks::index)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(tasks::index)?)
        .form([("title", "Call the bank")])
        .await
        .assert_redirect_to(route!(sessions::create)?);

    Ok(())
}

#[laravel::test]
async fn the_list_shows_live_top_level_tasks_newest_first(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let older = Task::factory().create().await?;
    app.travel(1.seconds());
    let newer = Task::factory().create().await?;
    Task::factory().subtask_of(&older).create().await?;
    Task::factory().trashed().create().await?;

    app.get(all()?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("tasks/Index")
        .has_count("tasks.data", 2)
        .equals("tasks.data.0.id", newer.id.to_string())
        .equals("tasks.data.1.id", older.id.to_string())
        .equals("tasks.data.0.status", "inbox")
        .equals("detail", None::<String>)
        .has("today")
        .equals("messages.tasks.newTask", "New task");

    Ok(())
}

#[laravel::test]
async fn tasks_b03_a_row_carries_its_band(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let today = laravel::time::today();

    Task::factory().create().await?;
    for days in [8, 7, 0, -1] {
        Task::factory().due(today.saturating_add(days.days())).create().await?;
    }
    Task::factory().due(today).completed().create().await?;

    app.get(all()?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 5)
        .equals("tasks.data.0.band", "overdue")
        .equals("tasks.data.1.band", "today")
        .equals("tasks.data.2.band", "week")
        .equals("tasks.data.3.band", "later")
        .equals("tasks.data.4.band", "nodate");

    Ok(())
}

#[laravel::test]
async fn ep_b30_opening_a_record_reloads_only_the_detail(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = create!(Task::factory() { title: "Renew the lease" }).await?;

    let page = app
        .get(record(&task.id.to_string())?)
        .acting_as(&user)
        .await
        .assert_inertia();

    page.equals("detail.id", task.id.to_string())
        .equals("detail.title", "Renew the lease")
        .equals("detail.revision", 1)
        .has("detail.updated_at");

    page.reload_only(&["detail"])
        .await
        .equals("detail.id", task.id.to_string())
        .missing("tasks");

    Ok(())
}

#[laravel::test]
async fn ep_b03_a_record_outside_the_list_still_opens(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let parent = Task::factory().create().await?;
    let subtask = Task::factory().subtask_of(&parent).create().await?;

    app.get(record(&subtask.id.to_string())?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 1)
        .equals("detail.id", subtask.id.to_string());

    Ok(())
}

#[laravel::test]
async fn ep_b04_an_unknown_record_has_no_detail(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for panel in [laravel::str::uuid7().to_string(), "not-an-id".to_owned()] {
        app.get(record(&panel)?)
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("detail", None::<String>);
    }

    Ok(())
}

#[laravel::test]
async fn tasks_b01_a_task_needs_only_a_title(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Task::factory().create().await?;

    app.post(route!(tasks::store)?)
        .acting_as(&user)
        .form([("title", "  Call the bank  "), ("description", "")])
        .await
        .assert_redirect();

    let task = Task::query()
        .filter(Task::title.eq("Call the bank"))
        .first_or_fail()
        .await?;

    app.get(record(&task.id.to_string())?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.title", "Call the bank")
        .equals("detail.status", "inbox")
        .equals("detail.priority", None::<String>)
        .equals("detail.due_date", None::<String>)
        .has_count("tasks.data", 2);

    assert_eq!(task.status, TaskStatus::Inbox);
    assert_eq!(task.description, None);
    assert_eq!(task.sort_order, 1);
    assert_eq!(task.created_by, Some(user.id));
    assert_eq!(task.search_text, "call the bank\n");

    Ok(())
}

#[laravel::test]
async fn tasks_b01_a_new_task_takes_an_open_status(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post(route!(tasks::store)?)
        .acting_as(&user)
        .form([("title", "Chase the invoice"), ("status", "waiting_on")])
        .await
        .assert_redirect();

    let task = Task::query().first_or_fail().await?;
    assert_eq!(task.status, TaskStatus::WaitingOn);

    app.post(route!(tasks::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("title", "Already done"), ("status", "completed")])
        .await
        .assert_redirect_back_with_errors(&["status"]);

    assert_eq!(Task::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn tasks_b01_a_task_without_a_title_is_refused(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post(route!(tasks::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("title", " "), ("priority", "high")])
        .await
        .assert_redirect_back_with_errors(&["title"]);

    app.post(route!(tasks::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("title", "x".repeat(501))])
        .await
        .assert_redirect_back_with_errors(&["title"]);

    assert_eq!(Task::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn ep_b49_a_record_lists_its_activity_newest_first_with_repeats_folded(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { name: "Noura" }).await?;
    let task = create!(Task::factory() { title: "Renew the lease" }).await?;
    let untouched = Task::factory().create().await?;

    for (revision, title) in [(1, "Renew the office lease"), (2, "Renew the lease today")] {
        app.patch(route!(tasks::update, &task)?)
            .acting_as(&user)
            .json(json!({"revision": revision, "title": title}))
            .await
            .assert_redirect();
    }

    app.post(route!(task_completions::store, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 3, "op": "0195c1f0-0000-7000-8000-000000000049"}))
        .await
        .assert_redirect();

    app.get(record(&task.id.to_string())?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.activity", 2)
        .equals("detail.activity.0.action", "task.completed")
        .equals("detail.activity.0.actor", "Noura")
        .has("detail.activity.0.at")
        .equals("detail.activity.1.action", "task.title_changed");

    app.get(record(&untouched.id.to_string())?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.activity", 0);

    Ok(())
}

#[laravel::test]
async fn ep_b49_a_record_s_activity_includes_what_was_done_to_its_subtasks(app: Application) -> laravel::Result<()> {
    let user = create!(User::factory() { name: "Noura" }).await?;
    let task = Task::factory().create().await?;

    app.post(route!(tasks::store)?)
        .acting_as(&user)
        .json(json!({"title": "Book the room", "parent_id": task.id}))
        .await
        .assert_redirect();

    let subtask = Task::query()
        .filter(Task::parent_id.eq(task.id))
        .first_or_fail()
        .await?;

    app.post(route!(task_completions::store, &subtask)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "op": "0195c1f0-0000-7000-8000-000000000050"}))
        .await
        .assert_redirect();

    app.get(record(&task.id.to_string())?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.activity", 2)
        .equals("detail.activity.0.action", "subtask.completed")
        .equals("detail.activity.0.about", "Book the room")
        .equals("detail.activity.1.action", "subtask.added")
        .equals("detail.activity.1.actor", "Noura");

    Ok(())
}
