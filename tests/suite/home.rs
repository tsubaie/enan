use app::http::handlers::{home, sessions};
use app::models::{Person, Task, TaskStatus, User};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

#[laravel::test]
async fn the_home_page_renders_in_english_by_default(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_see(r#"<html lang="en" dir="ltr" class="dark" data-wallpaper="jade" data-wallpaper-tone="dark">"#)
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
        .assert_see(r#"<html lang="ar" dir="rtl" class="dark" data-wallpaper="jade" data-wallpaper-tone="dark">"#)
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
        .equals("home.today.items.0.title", "Due now");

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
async fn home_b10_waiting_is_a_chase_list_by_holder(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let today = laravel::time::today();
    let busy = Person::factory().create().await?;
    let light = Person::factory().create().await?;
    let gone = Person::factory().trashed().create().await?;
    let waiting = || Task::factory().status(TaskStatus::WaitingOn);

    waiting()
        .owned_by(&busy)
        .due(today.saturating_sub(5.days()))
        .create()
        .await?;
    waiting().owned_by(&busy).create().await?;
    waiting()
        .owned_by(&light)
        .due(today.saturating_add(4.days()))
        .create()
        .await?;
    // A larger workload with no late items comes after an overdue commitment.
    waiting().owned_by(&light).create().await?;
    waiting().owned_by(&light).create().await?;
    waiting().owned_by(&gone).create().await?;
    waiting().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("home.waiting.count", 7)
        .has_count("home.waiting.holders", 3)
        .equals("home.waiting.holders.0.person.id", busy.id.to_string())
        .equals("home.waiting.holders.0.count", 2)
        .equals("home.waiting.holders.0.late", 1)
        .equals("home.waiting.holders.1.person.id", light.id.to_string())
        .equals(
            "home.waiting.holders.1.earliest",
            today.saturating_add(4.days()).to_string(),
        )
        .equals("home.waiting.holders.2.person", serde_json::Value::Null)
        .equals("home.waiting.holders.2.count", 2);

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
async fn home_b19_counts_visible_outcomes_and_opens_only_the_selected_day(app: Application) -> laravel::Result<()> {
    use app::http::handlers::committee_decisions;
    use app::models::{Committee, CommitteeDecision};

    app.travel_to(
        laravel::time::civil::date(2025, 10, 31)
            .at(10, 0, 0, 0)
            .in_tz("UTC")?
            .timestamp(),
    );
    Task::factory().completed().create().await?;
    app.travel_to(
        laravel::time::civil::date(2026, 1, 14)
            .at(10, 0, 0, 0)
            .in_tz("UTC")?
            .timestamp(),
    );
    let user = User::factory().admin().create().await?;
    let other = User::factory().scoped().create().await?;
    let person = Person::factory().create().await?;
    let day = app::support::tasks::today()?;
    let parent = Task::factory().completed().create().await?;
    Task::factory().subtask_of(&parent).completed().create().await?;
    Task::factory().completed().trashed().create().await?;
    Task::factory().completed().owned_by(&person).create().await?;
    let committee = Committee::factory().create().await?;
    app.post(route!(committee_decisions::store, &committee)?)
        .acting_as(&user)
        .form([("title", "Review budget"), ("decision_date", "2025-05-01")])
        .await
        .assert_redirect();
    let decision = CommitteeDecision::query().first_or_fail().await?;
    let url = format!("/committees/{}/decisions/{}", committee.id, decision.id);
    app.patch(url.clone())
        .acting_as(&user)
        .json(json!({"revision":decision.revision, "status":"implemented"}))
        .await
        .assert_redirect();
    let detail = format!("/?day={day}");
    let key = format!("home.achievements.days.{day}");
    app.get(detail.clone())
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("home.achievements.start", "2025-11-01")
        .missing("home.achievements.days.2025-10-31")
        .equals(&key, json!({"tasks":1,"delegated":1,"decisions":1}))
        .has_count("achievementDay.items", 3)
        .equals("achievementDay.items.2.title", "Review budget");
    app.get(detail.clone())
        .acting_as(&other)
        .await
        .assert_inertia()
        .missing(&key)
        .has_count("achievementDay.items", 0);
    app.patch(url.clone())
        .acting_as(&user)
        .json(json!({"revision":decision.revision+1, "status":"pending_implementation"}))
        .await
        .assert_redirect();
    app.get("/")
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals(&key, json!({"tasks":1,"delegated":1,"decisions":0}))
        .equals("achievementDay", serde_json::Value::Null);
    Ok(())
}
