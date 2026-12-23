use app::actions::notifications::emit;
use app::actions::{reminders, settings};
use app::http::handlers::notification_read_all;
use app::jobs::{PurgeNotifications, SendKpiReminders, SendTaskReminders};
use app::models::{Kpi, KpiReading, Notification, NotificationKind, NotificationSubject, Person, Task, User};
use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;

async fn member(name: &'static str) -> laravel::Result<(User, Person)> {
    let user = User::factory().create().await?;
    let person = create!(Person::factory().named(name).assignable() { user_id: user.id }).await?;

    Ok((user, person))
}

async fn kinds(user: &User) -> laravel::Result<Vec<NotificationKind>> {
    Ok(Notification::query()
        .filter(Notification::user_id.eq(user.id))
        .order_by(Notification::kind)
        .get()
        .await?
        .into_iter()
        .map(|line| line.kind)
        .collect())
}

async fn read_all(app: &Application, user: &User) {
    app.post(route!(notification_read_all::store).unwrap())
        .acting_as(user)
        .json(json!({}))
        .await
        .assert_redirect();
}

#[laravel::test]
async fn notif_b18_an_open_tasks_owner_hears_on_the_day_it_is_due_and_once_when_it_is_late(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(date(2026, 12, 8).at(10, 0, 0, 0).in_tz("UTC")?.timestamp());
    let (owner, person) = member("Amal Hassan").await?;
    let today = laravel::now().date();
    Task::factory().owned_by(&person).due(today).create().await?;
    Task::factory()
        .owned_by(&person)
        .due(today.saturating_sub(3.days()))
        .create()
        .await?;
    // Not news: done, due later, too long late, or nobody's.
    Task::factory()
        .owned_by(&person)
        .due(today)
        .completed()
        .create()
        .await?;
    Task::factory()
        .owned_by(&person)
        .due(today.saturating_add(1.days()))
        .create()
        .await?;
    Task::factory()
        .owned_by(&person)
        .due(today.saturating_sub(31.days()))
        .create()
        .await?;
    Task::factory().due(today).create().await?;

    app.job(SendTaskReminders).await.assert_succeeded();
    app.job(SendTaskReminders).await.assert_succeeded();

    let expected = vec![NotificationKind::TaskDueToday, NotificationKind::TaskOverdue];
    assert_eq!(kinds(&owner).await?, expected);

    // NOTIF-B19: told and read, a task is not told of again.
    read_all(&app, &owner).await;
    app.job(SendTaskReminders).await.assert_succeeded();

    assert_eq!(kinds(&owner).await?, expected);

    Ok(())
}

#[laravel::test]
async fn kpis_b30_the_owner_of_a_kpi_with_no_reading_this_period_is_reminded_once(
    app: Application,
) -> laravel::Result<()> {
    let (owner, person) = member("Amal Hassan").await?;
    create!(Kpi::factory() { owner_id: person.id }).await?;
    create!(Kpi::factory() { owner_id: person.id, reminders_enabled: false }).await?;
    let measured = create!(Kpi::factory() { owner_id: person.id }).await?;
    create!(KpiReading {
        kpi_id: measured.id,
        reading_date: laravel::now().date(),
        value: "5".parse::<Decimal>()?,
    })
    .await?;

    app.job(SendKpiReminders).await.assert_succeeded();
    app.job(SendKpiReminders).await.assert_succeeded();

    assert_eq!(kinds(&owner).await?, vec![NotificationKind::KpiReadingDue]);

    read_all(&app, &owner).await;
    app.job(SendKpiReminders).await.assert_succeeded();

    assert_eq!(kinds(&owner).await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn notif_b13_a_read_line_is_kept_thirty_days_and_an_unread_one_a_hundred_and_eighty(
    app: Application,
) -> laravel::Result<()> {
    let (reader, reading) = member("Amal Hassan").await?;
    let (sleeper, sleeping) = member("Sara Ali").await?;
    let task = Task::factory().create().await?;
    emit(
        None,
        NotificationKind::TaskDueToday,
        (NotificationSubject::Task, task.id),
        &[reading.id, sleeping.id],
    )
    .await?;
    read_all(&app, &reader).await;

    app.travel(29.days());
    app.job(PurgeNotifications).await.assert_succeeded();
    assert_eq!(Notification::query().count().await?, 2);

    app.travel(2.days());
    app.job(PurgeNotifications).await.assert_succeeded();
    app.job(PurgeNotifications).await.assert_succeeded();
    assert_eq!(kinds(&reader).await?.len(), 0);
    assert_eq!(kinds(&sleeper).await?.len(), 1);

    app.travel(150.days());
    app.job(PurgeNotifications).await.assert_succeeded();
    assert_eq!(Notification::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn notif_b18_the_reminders_follow_the_workspaces_clock_not_utc(app: Application) -> laravel::Result<()> {
    let (owner, person) = member("Amal Hassan").await?;
    settings::write(None, "workspace.timezone", &json!("Asia/Riyadh")).await?;
    Task::factory()
        .owned_by(&person)
        .due(date(2026, 12, 11))
        .create()
        .await?;

    // 22:30 UTC on the 10th is 01:30 on the 11th in Riyadh: the day has turned, the morning has not come.
    app.travel_to("2026-12-10T22:30:00Z".parse::<Timestamp>()?);
    assert!(!reminders::is_due().await?);

    // 01:00 UTC is 04:00 in Riyadh, and every hour after it still asks (a missed run is caught up).
    app.travel_to("2026-12-11T01:00:00Z".parse::<Timestamp>()?);
    assert!(reminders::is_due().await?);
    app.travel_to("2026-12-11T09:00:00Z".parse::<Timestamp>()?);
    assert!(reminders::is_due().await?);

    app.travel_to("2026-12-10T22:30:00Z".parse::<Timestamp>()?);
    app.job(SendTaskReminders).await.assert_succeeded();

    assert_eq!(kinds(&owner).await?, vec![NotificationKind::TaskDueToday]);

    Ok(())
}

#[laravel::test]
async fn kpis_b30_a_reading_dated_ahead_does_not_stand_for_this_period(app: Application) -> laravel::Result<()> {
    let (owner, person) = member("Amal Hassan").await?;
    let kpi = create!(Kpi::factory() { owner_id: person.id }).await?;
    create!(KpiReading {
        kpi_id: kpi.id,
        reading_date: laravel::now().date().saturating_add(1.days()),
        value: "5".parse::<Decimal>()?,
    })
    .await?;

    app.job(SendKpiReminders).await.assert_succeeded();

    assert_eq!(kinds(&owner).await?, vec![NotificationKind::KpiReadingDue]);

    Ok(())
}

#[laravel::test]
async fn notif_b19_a_late_task_given_to_someone_else_tells_its_new_owner(app: Application) -> laravel::Result<()> {
    let (first, first_person) = member("Amal Hassan").await?;
    let (second, second_person) = member("Sara Ali").await?;
    let task = Task::factory()
        .owned_by(&first_person)
        .due(laravel::now().date().saturating_sub(2.days()))
        .create()
        .await?;

    app.job(SendTaskReminders).await.assert_succeeded();
    Task::query()
        .filter(Task::id.eq(task.id))
        .update()
        .owner_id(second_person.id)
        .await?;
    app.job(SendTaskReminders).await.assert_succeeded();

    assert_eq!(kinds(&first).await?, vec![NotificationKind::TaskOverdue]);
    assert_eq!(kinds(&second).await?, vec![NotificationKind::TaskOverdue]);

    Ok(())
}

#[laravel::test]
async fn kpis_b30_quarterly_kpi_is_not_reminded_again_after_30_day_notification_purge(
    app: Application,
) -> laravel::Result<()> {
    let (owner, person) = member("Amal Hassan").await?;
    let (second, second_person) = member("Sara Ali").await?;

    app.travel_to("2026-01-02T08:00:00Z".parse::<Timestamp>()?);
    let kpi = create!(Kpi::factory() {
        owner_id: person.id,
        frequency: app::models::Frequency::Quarterly,
    })
    .await?;

    app.job(SendKpiReminders).await.assert_succeeded();
    assert_eq!(kinds(&owner).await?, vec![NotificationKind::KpiReadingDue]);

    // Read and purge after 31 days (still inside Q1): no duplicate reminder is sent.
    Notification::query()
        .filter(Notification::user_id.eq(owner.id))
        .update()
        .read_at(laravel::now())
        .await?;
    app.travel(31.days());
    app.job(PurgeNotifications).await.assert_succeeded();
    assert_eq!(Notification::query().count().await?, 0);

    app.job(SendKpiReminders).await.assert_succeeded();
    assert_eq!(kinds(&owner).await?, vec![]);

    // Reassigning the KPI to another owner still notifies the new owner once for the quarter.
    Kpi::query()
        .filter(Kpi::id.eq(kpi.id))
        .update()
        .owner_id(second_person.id)
        .await?;
    app.job(SendKpiReminders).await.assert_succeeded();
    assert_eq!(kinds(&second).await?, vec![NotificationKind::KpiReadingDue]);

    Ok(())
}

#[laravel::test]
async fn notif_b21_a_snoozed_task_stays_quiet_until_it_wakes_and_notifies_once(
    app: Application,
) -> laravel::Result<()> {
    let (owner, person) = member("Amal Hassan").await?;
    let (snoozer, _) = member("Tariq Salem").await?;
    let today = laravel::now().date();
    let until = today.saturating_add(10.days());

    let owned = create!(Task::factory().owned_by(&person).due(today.saturating_sub(1.days())) {
        snoozed_until: Some(until),
        snoozed_by: Some(snoozer.id),
    })
    .await?;
    let unassigned = create!(Task::factory() {
        snoozed_until: Some(until),
        snoozed_by: Some(snoozer.id),
    })
    .await?;

    // While snoozed, neither overdue nor wake-up notifications are sent.
    app.job(SendTaskReminders).await.assert_succeeded();
    assert_eq!(kinds(&owner).await?, vec![]);
    assert_eq!(kinds(&snoozer).await?, vec![]);

    // Once the wake-up date arrives, running the job twice notifies once and clears the snooze.
    app.travel(10.days());
    app.job(SendTaskReminders).await.assert_succeeded();
    app.job(SendTaskReminders).await.assert_succeeded();

    assert_eq!(
        kinds(&owner).await?,
        vec![NotificationKind::TaskOverdue, NotificationKind::TaskSnoozeEnded]
    );
    assert_eq!(
        kinds(&snoozer).await?,
        vec![NotificationKind::TaskSnoozeEnded, NotificationKind::TaskSnoozeEnded]
    );
    assert_eq!(Task::find_or_fail(owned.id).await?.snoozed_until, None);
    assert_eq!(Task::find_or_fail(unassigned.id).await?.snoozed_until, None);

    Ok(())
}

#[laravel::test]
async fn notif_b18_kpis_b30_a_reminder_run_that_is_waiting_is_not_queued_twice(
    _app: Application,
) -> laravel::Result<()> {
    let queue = laravel::queue::fake();

    for _ in 0..2 {
        laravel::queue::dispatch(SendTaskReminders).await?;
        laravel::queue::dispatch(SendKpiReminders).await?;
    }

    queue.assert_pushed_times::<SendTaskReminders>(1);
    queue.assert_pushed_times::<SendKpiReminders>(1);

    Ok(())
}
