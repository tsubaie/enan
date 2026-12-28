use app::http::handlers::{home, sessions};
use app::models::{Kpi, KpiReading, KpiTarget, Person, Task, TaskStatus, User};
use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

#[laravel::test]
async fn the_home_page_renders_in_english_by_default(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see(r#"<html lang="en" dir="ltr" class="dark" data-wallpaper="jade" data-wallpaper-tone="dark" data-palette="graphite" data-accent="blue" style="--glow: 1.0">"#)
        .assert_inertia()
        .component("Home")
        .has("today")
        .equals("locale", "en")
        .equals("dir", "ltr")
        .equals("messages.home.title", "Your office, at a glance");

    Ok(())
}

#[laravel::test]
async fn the_home_page_follows_an_arabic_browser(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .header("accept-language", "ar-SA,ar;q=0.9,en;q=0.8")
        .await
        .assert_see(r#"<html lang="ar" dir="rtl" class="dark" data-wallpaper="jade" data-wallpaper-tone="dark" data-palette="graphite" data-accent="blue" style="--glow: 1.0">"#)
        .assert_inertia()
        .equals("locale", "ar")
        .equals("dir", "rtl")
        .equals("messages.home.title", "مكتبك، في لمحة")
        .equals("messages.common.brand", "عِنان");

    Ok(())
}

#[laravel::test]
async fn the_chosen_language_wins_over_the_browser(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .header("accept-language", "ar")
        .cookie("locale", "en")
        .await
        .assert_inertia()
        .equals("locale", "en");

    Ok(())
}

#[laravel::test]
async fn an_unsupported_browser_language_falls_back_to_english(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .header("accept-language", "fr-FR,fr;q=0.9")
        .await
        .assert_inertia()
        .equals("locale", "en");

    Ok(())
}

#[laravel::test]
async fn pages_receive_only_the_catalog_sections_they_use(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has("messages.common")
        .has("messages.home")
        .has("messages.tasks")
        .missing("messages.admin");

    Ok(())
}

#[laravel::test]
async fn guests_are_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    app.get(route!(home::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    Ok(())
}

#[laravel::test]
async fn a_missing_page_speaks_the_readers_language(app: Application) -> laravel::Result<()> {
    app.get("/no-such-page")
        .header("accept-language", "ar")
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("messages.errors.not_found", "لم يُعثَر على السجل المطلوب.")
        .equals("messages.errors.not_found_title", "الصفحة غير موجودة");

    Ok(())
}

#[laravel::test]
async fn home_b01_overdue_and_due_today_are_two_bands(app: Application) -> laravel::Result<()> {
    // Pinned to 10:00 UTC, before the 18:00 cutoff after which a task due today is overdue, so the
    // test reads the same "today" whatever the hour it runs at.
    app.travel_to(
        laravel::time::civil::date(2026, 12, 8)
            .at(10, 0, 0, 0)
            .in_tz("UTC")?
            .timestamp(),
    );
    let user = User::factory().create().await?;
    let today = laravel::time::today();

    Task::factory()
        .titled("Late")
        .due(today.saturating_sub(2.days()))
        .create()
        .await?;
    Task::factory()
        .titled("Long late")
        .due(today.saturating_sub(40.days()))
        .create()
        .await?;
    Task::factory().titled("Due now").due(today).create().await?;
    Task::factory().due(today).completed().create().await?;
    Task::factory().due(today.saturating_add(3.days())).create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("home.overdue.count", 2)
        .equals("home.overdue.stale", 1)
        .equals("home.today.count", 1)
        .equals("home.today.items.0.title", "Due now")
        // HOME-B19: the completed task due today counts towards the day's progress.
        .equals("home.done_today", 1);

    Ok(())
}

#[laravel::test]
async fn home_b14_the_week_counts_each_day_from_today(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let today = laravel::time::today();

    Task::factory().due(today).create().await?;
    Task::factory().due(today.saturating_add(2.days())).create().await?;
    Task::factory().due(today.saturating_add(2.days())).create().await?;
    Task::factory().due(today.saturating_add(7.days())).create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("home.week", 7)
        .equals("home.week.0.date", today.to_string())
        .equals("home.week.0.count", 1)
        .equals("home.week.1.count", 0)
        .equals("home.week.2.count", 2)
        .equals("home.week.6.count", 0);

    Ok(())
}

#[laravel::test]
async fn home_b10_waiting_lists_tasks_by_urgency_with_owner(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let today = laravel::time::today();
    let wajd = Person::factory().named("Wajd").create().await?;
    let talal = Person::factory().named("Talal").create().await?;
    let gone = Person::factory().trashed().create().await?;
    let waiting = || Task::factory().status(TaskStatus::WaitingOn);

    waiting()
        .titled("Later review")
        .owned_by(&talal)
        .due(today.saturating_add(10.days()))
        .create()
        .await?;
    waiting()
        .titled("Urgent overdue")
        .owned_by(&talal)
        .due(today.saturating_sub(5.days()))
        .create()
        .await?;
    waiting()
        .titled("Due tomorrow")
        .owned_by(&wajd)
        .due(today.saturating_add(1.days()))
        .create()
        .await?;
    waiting().titled("Trashed owner").owned_by(&gone).create().await?;
    waiting().titled("Unassigned follow-up").create().await?;
    // One more than the panel's twenty rows: the list stops there and the count does not.
    for _ in 6..=21 {
        waiting().titled("Another waiting").create().await?;
    }

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("home.waiting.count", 21)
        .has_count("home.waiting.items", 20)
        .equals("home.waiting.items.0.title", "Urgent overdue")
        .equals("home.waiting.items.0.owner.id", talal.id.to_string())
        .equals("home.waiting.items.0.band", "overdue")
        .equals("home.waiting.items.1.title", "Due tomorrow")
        .equals("home.waiting.items.1.owner.id", wajd.id.to_string())
        .equals("home.waiting.items.2.title", "Later review");

    Ok(())
}

#[laravel::test]
async fn home_b08_a_write_from_the_page_skips_the_summary_until_it_is_asked_for(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Task::factory().due(laravel::time::today()).create().await?;

    let page = app.get(route!(home::show)?).acting_as(&user).await.assert_inertia();

    page.has("home.today.count");
    page.reload_only(&["nav"]).await.missing("home");
    page.reload_only(&["home"]).await.equals("home.today.count", 1);

    Ok(())
}

#[laravel::test]
async fn home_b17_only_visible_pending_decisions_are_briefed_oldest_first(app: Application) -> laravel::Result<()> {
    use app::http::handlers::committee_decisions;
    use app::models::Committee;

    let admin = User::factory().admin().create().await?;
    let scoped = User::factory().scoped().create().await?;
    let committee = Committee::factory().named("Finance").create().await?;
    for (title, status, date) in [
        ("Budget", "pending_implementation", "2025-05-02"),
        ("Review", "pending_implementation", "2025-05-01"),
        ("Closed", "implemented", "2025-04-01"),
        ("Later", "deferred", "2025-03-01"),
    ] {
        app.post(route!(committee_decisions::store, &committee)?)
            .acting_as(&admin)
            .form([("title", title), ("status", status), ("decision_date", date)])
            .await
            .assert_redirect();
    }

    app.get(route!(home::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("home.decisions.count", 2)
        .equals("home.decisions.items.0.title", "Review")
        .equals("home.decisions.items.0.committee_name", "Finance")
        .equals("home.decisions.items.1.title", "Budget")
        .missing("home.notes")
        .missing("home.committees");

    app.get(route!(home::show)?)
        .acting_as(&scoped)
        .await
        .assert_inertia()
        .equals("home.decisions.count", 0)
        .has_count("home.decisions.items", 0);

    Committee::query()
        .filter(Committee::id.eq(committee.id))
        .update()
        .status(app::models::CommitteeStatus::Archived)
        .await?;
    app.get(route!(home::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("home.decisions.count", 0);

    Ok(())
}

#[laravel::test]
async fn home_b20_each_counter_shows_its_past_days_as_they_were(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;

    app.travel_to("2026-12-10T09:00:00Z".parse::<laravel::time::Timestamp>()?);
    let due = app::support::tasks::today()?;
    Task::factory().titled("Late").due(due).create().await?;
    let moved = Task::factory()
        .titled("Moved")
        .status(TaskStatus::WaitingOn)
        .due(due)
        .create()
        .await?;

    app.travel_to("2026-12-13T09:00:00Z".parse::<laravel::time::Timestamp>()?);
    app.patch(route!(app::http::handlers::tasks::update, &moved)?)
        .acting_as(&user)
        .json(json!({ "revision": moved.revision, "due_date": "2026-12-20" }))
        .await
        .assert_redirect();

    // From the 10th, when the first task was entered, to today, the 13th; the moved task still counts as
    // late on the 11th and 12th.
    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("home.trends.overdue", json!([0, 2, 2, 1]))
        .equals("home.trends.today", json!([2, 0, 0, 0]))
        .equals("home.trends.waiting", json!([1, 1, 1, 1]));

    Ok(())
}

#[laravel::test]
async fn home_b20_the_kpi_counter_shows_its_past_days_as_they_were(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;

    app.travel_to("2026-12-10T09:00:00Z".parse::<laravel::time::Timestamp>()?);
    let kpi = Kpi::factory().create().await?;
    create!(KpiTarget {
        kpi_id: kpi.id,
        year: 2026,
        period: 4,
        target_value: "100".parse::<Decimal>()?,
    })
    .await?;

    // Dated the 10th but entered on the 12th, so the KPI had no reading on the 10th and 11th.
    app.travel_to("2026-12-12T09:00:00Z".parse::<laravel::time::Timestamp>()?);
    create!(KpiReading {
        kpi_id: kpi.id,
        reading_date: laravel::time::civil::date(2026, 12, 10),
        value: "100".parse::<Decimal>()?,
    })
    .await?;

    app.travel_to("2026-12-13T09:00:00Z".parse::<laravel::time::Timestamp>()?);
    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("home.trends.kpis", json!([1, 1, 0, 0]));

    Ok(())
}
