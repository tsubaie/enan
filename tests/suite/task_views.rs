use app::http::handlers::tasks;
use app::models::{Task, TaskPriority, TaskStatus, User};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const VIEWS: [&str; 10] = [
    "all",
    "today",
    "overdue",
    "upcoming",
    "next",
    "waiting",
    "inbox",
    "someday",
    "completed",
    "trash",
];

fn list(query: &str) -> laravel::Result<String> {
    Ok(format!("{}?{query}", route!(tasks::index)?))
}

async fn office() -> laravel::Result<()> {
    let today = laravel::time::today();
    let parent = Task::factory().create().await?;

    Task::factory().subtask_of(&parent).due(today).create().await?;
    Task::factory()
        .status(TaskStatus::NextAction)
        .due(today)
        .create()
        .await?;
    Task::factory()
        .status(TaskStatus::NextAction)
        .due(today.saturating_sub(1.days()))
        .create()
        .await?;
    Task::factory()
        .status(TaskStatus::WaitingOn)
        .due(today.saturating_add(7.days()))
        .create()
        .await?;
    Task::factory()
        .status(TaskStatus::Someday)
        .due(today.saturating_add(8.days()))
        .create()
        .await?;
    Task::factory().completed().create().await?;
    Task::factory().trashed().create().await?;

    Ok(())
}

#[laravel::test]
async fn tasks_b04_b16_each_view_lists_what_its_count_says(app: Application) -> laravel::Result<()> {
    // Pinned to 10:00 UTC, before the 18:00 cutoff after which a task due today is overdue, so the
    // test reads the same "today" whatever the hour it runs at.
    app.travel_to(
        laravel::time::civil::date(2026, 12, 8)
            .at(10, 0, 0, 0)
            .in_tz("UTC")?
            .timestamp(),
    );
    let user = User::factory().create().await?;
    office().await?;

    let expected = [5, 2, 1, 1, 2, 1, 1, 1, 1, 1];

    for (view, rows) in VIEWS.into_iter().zip(expected) {
        app.get(list(&format!("view={view}"))?)
            .acting_as(&user)
            .await
            .assert_ok()
            .assert_inertia()
            .equals("filters.view", view)
            .has_count("tasks.data", rows)
            .equals(&format!("counts.{view}"), rows);
    }

    Ok(())
}

#[laravel::test]
async fn tasks_b04_completed_reaches_back_ninety_days(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Task::factory().completed().create().await?;

    app.travel(89.days());
    app.get(list("view=completed")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 1);

    app.travel(2.days());
    app.get(list("view=completed")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 0);

    Ok(())
}

#[laravel::test]
async fn tasks_b18_the_list_opens_on_today_when_something_is_due(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Task::factory().status(TaskStatus::NextAction).create().await?;

    app.get(route!(tasks::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("filters.view", "next")
        .equals("filters.default_view", "next")
        .has_count("tasks.data", 1);

    Task::factory().due(laravel::time::today()).create().await?;

    app.get(route!(tasks::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("filters.view", "today")
        .equals("filters.default_view", "today")
        .has_count("tasks.data", 1);

    Ok(())
}

#[laravel::test]
async fn tasks_b06_search_folds_case_and_arabic_letter_forms(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Task::factory().titled("Renew the LEASE").create().await?;
    Task::factory().titled("مراجعة الأَداء السنوي").create().await?;
    Task::factory()
        .titled("Call the bank")
        .status(TaskStatus::NextAction)
        .create()
        .await?;

    for (phrase, title) in [
        ("lease", "Renew the LEASE"),
        ("LeAsE", "Renew the LEASE"),
        ("الاداء", "مراجعة الأَداء السنوي"),
    ] {
        app.get(list(&format!("view=all&q={phrase}"))?)
            .acting_as(&user)
            .await
            .assert_inertia()
            .equals("filters.q", phrase)
            .has_count("tasks.data", 1)
            .equals("tasks.data.0.title", title)
            .equals("counts.all", 1)
            .equals("counts.inbox", 1)
            .equals("counts.next", 0);
    }

    app.get(list("view=all&q=nothing-like-it")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 0)
        .equals("counts.all", 0);

    Ok(())
}

#[laravel::test]
async fn tasks_b07_the_default_order_is_date_then_priority_then_newest(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let today = laravel::time::today();

    Task::factory().titled("undated, older").create().await?;
    app.travel(1.seconds());
    Task::factory().titled("undated, newer").create().await?;
    Task::factory()
        .titled("undated, urgent")
        .priority(TaskPriority::Urgent)
        .create()
        .await?;
    Task::factory()
        .titled("today, low")
        .due(today)
        .priority(TaskPriority::Low)
        .create()
        .await?;
    Task::factory()
        .titled("today, high")
        .due(today)
        .priority(TaskPriority::High)
        .create()
        .await?;
    Task::factory()
        .titled("late")
        .due(today.saturating_sub(3.days()))
        .create()
        .await?;

    let page = app.get(list("view=all")?).acting_as(&user).await.assert_inertia();
    let order = [
        "late",
        "today, high",
        "today, low",
        "undated, urgent",
        "undated, newer",
        "undated, older",
    ];

    for (index, title) in order.into_iter().enumerate() {
        page.equals(&format!("tasks.data.{index}.title"), title);
    }

    Ok(())
}

#[laravel::test]
async fn tasks_b07_a_chosen_sort_replaces_the_default(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let today = laravel::time::today();

    Task::factory()
        .titled("b")
        .priority(TaskPriority::Low)
        .due(today)
        .create()
        .await?;
    app.travel(1.seconds());
    Task::factory()
        .titled("c")
        .priority(TaskPriority::Urgent)
        .create()
        .await?;
    app.travel(1.seconds());
    Task::factory()
        .titled("a")
        .due(today.saturating_add(2.days()))
        .create()
        .await?;

    for (sort, order) in [
        ("title", ["a", "b", "c"]),
        ("priority", ["c", "b", "a"]),
        ("due_date", ["b", "a", "c"]),
        ("created_at", ["a", "c", "b"]),
        ("updated_at", ["a", "c", "b"]),
    ] {
        let page = app
            .get(list(&format!("view=all&sort={sort}"))?)
            .acting_as(&user)
            .await
            .assert_inertia();

        page.equals("filters.sort", sort);
        for (index, title) in order.into_iter().enumerate() {
            page.equals(&format!("tasks.data.{index}.title"), title);
        }
    }

    Ok(())
}

#[laravel::test]
async fn ep_b47_the_list_arrives_twenty_rows_at_a_time(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Task::factory().count(25).create().await?;

    app.get(list("view=all")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 20)
        .equals("counts.all", 25);

    app.get(list("view=all&page=2")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 5);

    Ok(())
}

#[laravel::test]
async fn tasks_b05_facets_narrow_the_rows_and_the_counts_together(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let day = laravel::time::today().saturating_add(3.days());

    Task::factory()
        .titled("Urgent on the day")
        .priority(TaskPriority::Urgent)
        .due(day)
        .create()
        .await?;
    Task::factory()
        .titled("Low on the day")
        .priority(TaskPriority::Low)
        .due(day)
        .create()
        .await?;
    Task::factory()
        .titled("Urgent, undated")
        .priority(TaskPriority::Urgent)
        .create()
        .await?;
    Task::factory().titled("Neither").create().await?;

    app.get(list("view=all&priority=urgent")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("filters.priority", "urgent")
        .has_count("tasks.data", 2)
        .equals("counts.all", 2)
        .equals("counts.upcoming", 1)
        .equals("counts.inbox", 2);

    app.get(list(&format!("view=all&due={day}"))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("filters.due", day.to_string())
        .has_count("tasks.data", 2)
        .equals("counts.all", 2);

    app.get(list(&format!("view=all&priority=urgent&due={day}&q=urgent"))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 1)
        .equals("tasks.data.0.title", "Urgent on the day")
        .equals("counts.all", 1);

    // TASKS-B17: the sidebar's number ignores the list's own facets.
    Task::factory()
        .due(laravel::time::today().saturating_sub(2.days()))
        .create()
        .await?;
    app.get(list("view=all&priority=urgent")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("nav.overdue", 1);

    Ok(())
}

#[laravel::test]
async fn an_unknown_facet_value_is_ignored(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Task::factory().create().await?;

    app.get(list("view=all&priority=enormous&due=someday")?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("filters.priority", None::<String>)
        .equals("filters.due", None::<String>)
        .has_count("tasks.data", 1);

    Ok(())
}

#[laravel::test]
async fn an_unknown_view_or_sort_falls_back_to_the_default(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(list("view=everything&sort=colour")?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("filters.view", "next")
        .equals("filters.sort", None::<String>);

    Ok(())
}
