use app::http::handlers::{sessions, tasks};
use app::models::{Task, TaskStatus, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

/// The list with one record open (ADR 0086).
fn record(id: &str) -> laravel::Result<String> {
    Ok(format!("{}?panel={id}", route!(tasks::index)?))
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

    app.get(route!(tasks::index)?)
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
    let later = Task::factory().due(today.saturating_add(8.days()));
    let week = Task::factory().due(today.saturating_add(7.days()));
    let overdue = Task::factory().due(today.saturating_sub(1.days()));

    // Created a second apart, so the newest-first list is in the reverse of this order...
    for task in [later, week, Task::factory().due(today), overdue, Task::factory()] {
        task.create().await?;
        app.travel(1.seconds());
    }
    Task::factory().due(today).completed().create().await?;

    app.get(route!(tasks::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("tasks.data.0.band", None::<String>)
        .equals("tasks.data.1.band", "nodate")
        .equals("tasks.data.2.band", "overdue")
        .equals("tasks.data.3.band", "today")
        .equals("tasks.data.4.band", "week")
        .equals("tasks.data.5.band", "later");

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

    // The new record opens, and the list behind it has the new row...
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
