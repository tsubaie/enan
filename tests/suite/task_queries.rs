use std::sync::atomic::{AtomicUsize, Ordering};

use app::http::handlers::tasks;
use app::models::{Kpi, Task, User};
use laravel::db;
use laravel::testing::prelude::*;

// The listener outlives the test, so this file holds one test and nothing else...
static QUERIES: AtomicUsize = AtomicUsize::new(0);

async fn queries_for_the_list(app: &Application, user: &User, rows: usize) -> laravel::Result<usize> {
    let before = QUERIES.load(Ordering::SeqCst);

    app.get(format!("{}?view=all", route!(tasks::index)?))
        .acting_as(user)
        .await
        .assert_inertia()
        .has_count("tasks.data", rows);

    Ok(QUERIES.load(Ordering::SeqCst) - before)
}

#[laravel::test]
async fn the_list_page_asks_the_same_few_questions_however_long_it_is(app: Application) -> laravel::Result<()> {
    db::listen(|_| {
        QUERIES.fetch_add(1, Ordering::SeqCst);
    });

    let user = User::factory().create().await?;
    Task::factory().create().await?;
    // With no KPI the sidebar's count of them (KPIS-B34) stops early, and its cost would go unseen.
    Kpi::factory().create().await?;

    // Warm the per-application settings cache so both measurements compare steady-state requests.
    queries_for_the_list(&app, &user, 1).await?;

    let short = queries_for_the_list(&app, &user, 1).await?;

    for _ in 0..8 {
        let parent = Task::factory().create().await?;

        Task::factory().subtask_of(&parent).create().await?;
        Task::factory().subtask_of(&parent).completed().create().await?;
    }

    let long = queries_for_the_list(&app, &user, 9).await?;

    assert_eq!(long, short, "rows or their checklists added queries");
    // One since each task names its committee (COMM-B03): one more eager load, whatever the number of rows.
    // One of these reads the workspace's settings (time zone, name, wallpaper, theme) for the request: ADMIN-B07.
    // One reads the directory a comment mentions people from (EP-B54), whatever the number of rows.
    // One counts the reader's unread notifications for the bell (NOTIF-B04).
    // Three more read the KPIs' readings and targets for the sidebar's count once there is a KPI (KPIS-B34).
    assert!(long <= 15, "the list page ran {long} queries");

    Ok(())
}
