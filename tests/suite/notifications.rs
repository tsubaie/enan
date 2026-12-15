use app::actions::notifications::emit;
use app::events::TaskAssigned;
use app::http::handlers::{
    comments, kpi_readings, kpi_targets, notes, notification_read_all, notification_reads, notifications, sessions,
    tasks,
};
use app::listeners::notifications::tell_the_new_owner;
use app::models::{
    Kpi, KpiReading, KpiTarget, Note, Notification, NotificationKind, NotificationSubject, Person, Task, User,
};
use app::support::kpis::Period;
use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::testing::prelude::*;

/// A member and the person they are in the directory (ADMIN-B06).
async fn member(name: &'static str) -> laravel::Result<(User, Person)> {
    let user = User::factory().create().await?;
    let person = create!(Person::factory().named(name).assignable() { user_id: user.id }).await?;

    Ok((user, person))
}

async fn lines(user: &User) -> laravel::Result<Vec<Notification>> {
    Notification::query()
        .filter(Notification::user_id.eq(user.id))
        .order_by(Notification::created_at.desc())
        .order_by(Notification::id.desc())
        .get()
        .await
}

async fn assign(app: &Application, actor: &User, task: &Task, revision: i64, owner: &Person) {
    app.patch(route!(tasks::update, task).unwrap())
        .acting_as(actor)
        .json(json!({"revision": revision, "owner_id": owner.id}))
        .await
        .assert_redirect();
}

#[laravel::test]
async fn a_guest_cannot_read_notifications(app: Application) -> laravel::Result<()> {
    let (user, person) = member("Amal Hassan").await?;
    let task = Task::factory().create().await?;
    emit(
        None,
        NotificationKind::TaskDueToday,
        (NotificationSubject::Task, task.id),
        &[person.id],
    )
    .await?;
    let line = lines(&user).await?.remove(0);

    app.get(route!(notifications::index)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(notification_reads::store, &line)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(notification_read_all::store)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert!(lines(&user).await?[0].read_at.is_none());

    Ok(())
}

#[laravel::test]
async fn notif_b14_the_new_owner_of_a_task_is_told_once_and_never_of_their_own_doing(
    app: Application,
) -> laravel::Result<()> {
    let actor = create!(User::factory() { name: "Noura" }).await?;
    let (owner, person) = member("Amal Hassan").await?;
    let (_, other) = member("Sara Ali").await?;
    let task = Task::factory().titled("Call the bank").create().await?;

    assign(&app, &actor, &task, 1, &person).await;
    // NOTIF-B03, NOTIF-I02: given away and back while the line is unread, it is still one line.
    assign(&app, &actor, &task, 2, &other).await;
    assign(&app, &actor, &task, 3, &person).await;
    // NOTIF-B02: taking a task oneself is not news.
    let mine = Task::factory().create().await?;
    assign(&app, &owner, &mine, 1, &person).await;

    let written = lines(&owner).await?;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].kind, NotificationKind::TaskAssigned);
    assert_eq!(written[0].actor_id, Some(actor.id));

    app.get(route!(notifications::index)?)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .component("notifications/Index")
        .has_count("feed.items", 1)
        .equals("feed.unread", 1)
        .equals("feed.total", 1)
        .equals("feed.items.0.kind", "task.assigned")
        .equals("feed.items.0.title", "Call the bank")
        .equals("feed.items.0.actor", "Noura")
        .equals("feed.items.0.read", false)
        .equals("nav.notifications", 1);

    Ok(())
}

#[laravel::test]
async fn notif_b14_a_task_created_with_an_owner_tells_them(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let (owner, person) = member("Amal Hassan").await?;

    app.post(route!(tasks::store)?)
        .acting_as(&actor)
        .json(json!({"title": "Book the room", "owner_id": person.id}))
        .await
        .assert_redirect();

    assert_eq!(lines(&owner).await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn notif_b01_only_a_person_who_is_an_active_member_is_told(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let no_login = Person::factory().named("Guest Speaker").assignable().create().await?;
    let inactive = User::factory().inactive().create().await?;
    let left = create!(Person::factory().named("Left Us").assignable() { user_id: inactive.id }).await?;
    let first = Task::factory().create().await?;
    let second = Task::factory().create().await?;

    assign(&app, &actor, &first, 1, &no_login).await;
    assign(&app, &actor, &second, 1, &left).await;

    assert_eq!(Notification::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn notif_b05_opening_a_line_reads_it_and_goes_to_its_record(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let (owner, person) = member("Amal Hassan").await?;
    let stranger = User::factory().create().await?;
    let task = Task::factory().create().await?;
    assign(&app, &actor, &task, 1, &person).await;
    let line = lines(&owner).await?.remove(0);

    // NOTIF-I03: to anyone else the line does not exist.
    app.post(route!(notification_reads::store, &line)?)
        .acting_as(&stranger)
        .await
        .assert_not_found();
    assert!(lines(&owner).await?[0].read_at.is_none());

    app.post(route!(notification_reads::store, &line)?)
        .acting_as(&owner)
        .await
        .assert_redirect_to(format!("{}?view=all&panel={}", route!(tasks::index)?, task.id));

    assert!(lines(&owner).await?[0].read_at.is_some());
    app.get(route!(notifications::index)?)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .equals("feed.unread", 0)
        .equals("feed.items.0.read", true)
        .equals("nav.notifications", 0);

    // NOTIF-B03: once read, the same news is a new line.
    assign(&app, &actor, &task, 2, &person).await;
    assert_eq!(lines(&owner).await?.len(), 1);
    let (_, other) = member("Sara Ali").await?;
    assign(&app, &actor, &task, 3, &other).await;
    assign(&app, &actor, &task, 4, &person).await;
    assert_eq!(lines(&owner).await?.len(), 2);

    Ok(())
}

#[laravel::test]
async fn notif_b06_reassignment_hides_the_old_notification_from_a_scoped_member(
    app: Application,
) -> laravel::Result<()> {
    let actor = User::factory().admin().create().await?;
    let user = User::factory().scoped().create().await?;
    let person = create!(Person::factory().assignable() { user_id: user.id }).await?;
    let (_, next) = member("Next owner").await?;
    let task = Task::factory().create().await?;
    assign(&app, &actor, &task, 1, &person).await;
    let line = lines(&user).await?.remove(0);

    app.get(route!(notifications::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("feed.items.0.title", task.title.clone());

    assign(&app, &actor, &task, 2, &next).await;
    app.get(route!(notifications::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("feed.items", 0)
        .equals("feed.total", 0)
        .equals("feed.unread", 0)
        .equals("nav.notifications", 0)
        .reload_only(&["notices"])
        .await
        .has_count("notices", 0);
    app.post(route!(notification_reads::store, &line)?)
        .acting_as(&user)
        .await
        .assert_not_found();
    assert!(lines(&user).await?[0].read_at.is_none());

    Ok(())
}

#[laravel::test]
async fn notif_b06_a_line_about_a_record_in_the_trash_is_neither_shown_nor_counted(
    app: Application,
) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let (owner, person) = member("Amal Hassan").await?;
    let task = Task::factory().create().await?;
    assign(&app, &actor, &task, 1, &person).await;

    app.delete(route!(tasks::destroy, &task)?)
        .acting_as(&actor)
        .json(json!({"revision": 2, "op": laravel::str::uuid7()}))
        .await
        .assert_redirect();

    app.get(route!(notifications::index)?)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("feed.items", 0)
        .equals("feed.unread", 0)
        .equals("feed.total", 0);
    assert_eq!(lines(&owner).await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn notif_b08_all_lines_or_those_of_one_kind_are_read_at_once_and_the_page_filters_them(
    app: Application,
) -> laravel::Result<()> {
    let (owner, person) = member("Amal Hassan").await?;
    let task = Task::factory().create().await?;
    let kpi = Kpi::factory().create().await?;
    let task_line = (NotificationSubject::Task, task.id);
    emit(None, NotificationKind::TaskDueToday, task_line, &[person.id]).await?;
    emit(
        None,
        NotificationKind::KpiReadingDue,
        (NotificationSubject::Kpi, kpi.id),
        &[person.id],
    )
    .await?;

    app.post(route!(notification_read_all::store)?)
        .acting_as(&owner)
        .json(json!({"kind": "everything"}))
        .await
        .assert_invalid(&["kind"]);

    // NOTIF-B10: the kind filter narrows the list, never the bell's number.
    app.get(format!("{}?kind=kpis", route!(notifications::index)?))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("feed.items", 1)
        .equals("feed.items.0.kind", "kpi.reading_due")
        .equals("feed.total", 1)
        .equals("feed.unread", 2)
        .equals("filters.kind", "kpis");

    app.post(route!(notification_read_all::store)?)
        .acting_as(&owner)
        .from(&route!(notifications::index)?)
        .json(json!({"kind": "tasks"}))
        .await
        .assert_redirect_back_without_errors();

    // NOTIF-B11: the unread filter.
    app.get(format!("{}?unread=true", route!(notifications::index)?))
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("feed.items", 1)
        .equals("feed.items.0.kind", "kpi.reading_due")
        .equals("filters.unread", true);

    app.post(route!(notification_read_all::store)?)
        .acting_as(&owner)
        .from(&route!(notifications::index)?)
        .json(json!({}))
        .await
        .assert_redirect_back_without_errors();

    assert!(lines(&owner).await?.iter().all(|line| line.read_at.is_some()));

    Ok(())
}

#[laravel::test]
async fn notif_b07_the_bell_reads_its_lines_only_when_asked_unread_first(app: Application) -> laravel::Result<()> {
    let (owner, person) = member("Amal Hassan").await?;
    let read = Task::factory().titled("Read already").create().await?;
    let unread = Task::factory().titled("Still new").create().await?;
    emit(
        None,
        NotificationKind::TaskDueToday,
        (NotificationSubject::Task, unread.id),
        &[person.id],
    )
    .await?;
    app.travel(1.minutes());
    emit(
        None,
        NotificationKind::TaskDueToday,
        (NotificationSubject::Task, read.id),
        &[person.id],
    )
    .await?;
    let newest = lines(&owner).await?.remove(0);
    app.post(route!(notification_reads::store, &newest)?)
        .acting_as(&owner)
        .await
        .assert_redirect();

    app.get(route!(notifications::index)?)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .missing("notices")
        .reload_only(&["notices"])
        .await
        .has_count("notices", 2)
        .equals("notices.0.title", "Still new")
        .equals("notices.1.title", "Read already");

    Ok(())
}

#[laravel::test]
async fn notif_b15_a_note_tells_the_people_it_newly_mentions(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let (amal, _) = member("Amal Hassan").await?;
    let note = Note::factory().titled("Board minutes").create().await?;
    let write = async |revision: i64, content: &str| {
        app.patch(route!(notes::update, &note).unwrap())
            .acting_as(&actor)
            .json(json!({"revision": revision, "content": content}))
            .await
            .assert_redirect();
    };

    write(1, "Ask @Amal Hassan about the lease").await;
    // Still mentioned after a rewrite: nothing new to tell.
    let line = lines(&amal).await?.remove(0);
    app.post(route!(notification_reads::store, &line)?)
        .acting_as(&amal)
        .await
        .assert_redirect_to(format!("{}?panel={}", route!(notes::index)?, note.id));
    write(2, "Ask @Amal Hassan about the lease again").await;

    let written = lines(&amal).await?;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].kind, NotificationKind::NoteMentioned);
    assert_eq!(written[0].subject_id, note.id);

    Ok(())
}

#[laravel::test]
async fn notif_b16_a_comment_tells_the_people_it_mentions_about_the_record(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let (amal, _) = member("Amal Hassan").await?;
    let task = Task::factory().create().await?;
    let say = async |body: &str| {
        app.post(route!(comments::store).unwrap())
            .acting_as(&actor)
            .json(json!({"entity_type": "task", "entity_id": task.id, "body": body}))
            .await
            .assert_redirect();
    };

    say("No one is named here").await;
    say("@Amal Hassan can you check?").await;
    say("And again @Amal Hassan").await;

    let written = lines(&amal).await?;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].kind, NotificationKind::CommentMentioned);
    assert_eq!(written[0].subject_type, NotificationSubject::Task);
    assert_eq!(written[0].subject_id, task.id);

    Ok(())
}

#[laravel::test]
async fn notif_b17_the_owner_hears_when_a_reading_puts_a_kpi_off_target_until_one_puts_it_right(
    app: Application,
) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let (owner, person) = member("Amal Hassan").await?;
    let kpi = create!(Kpi::factory() { owner_id: person.id }).await?;
    let today = laravel::now().date();
    let period = Period::of(today, kpi.frequency);
    create!(KpiTarget {
        kpi_id: kpi.id,
        year: period.year,
        period: period.period,
        target_value: "100".parse::<Decimal>()?,
    })
    .await?;
    let record = async |value: i64, overwrite: bool| {
        app.post(route!(kpi_readings::store, &kpi).unwrap())
            .acting_as(&actor)
            .json(json!({"reading_date": today, "value": value, "overwrite": overwrite}))
            .await
            .assert_redirect();
    };

    record(40, false).await;

    let written = lines(&owner).await?;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].kind, NotificationKind::KpiOffTarget);
    assert!(written[0].read_at.is_none());

    // Another reading, good or bad, does not read the line for its owner.
    record(30, true).await;

    let written = lines(&owner).await?;
    assert_eq!(written.len(), 1);
    assert!(written[0].read_at.is_none());

    // The reading that puts it right reads the line for its owner.
    record(100, true).await;

    assert!(lines(&owner).await?[0].read_at.is_some());

    Ok(())
}

#[laravel::test]
async fn notif_b17_a_target_or_a_deleted_reading_that_changes_the_status_is_followed_too(
    app: Application,
) -> laravel::Result<()> {
    let actor = User::factory().admin().create().await?;
    let (owner, person) = member("Amal Hassan").await?;
    let kpi = create!(Kpi::factory() { owner_id: person.id }).await?;
    let today = laravel::now().date();
    let period = Period::of(today, kpi.frequency);
    let reading = create!(KpiReading {
        kpi_id: kpi.id,
        reading_date: today,
        value: "40".parse::<Decimal>()?,
    })
    .await?;

    // A target the reading falls far short of puts the KPI off target.
    app.put(route!(kpi_targets::update, &kpi)?)
        .acting_as(&actor)
        .json(json!({"items": [{"year": period.year, "period": period.period, "target_value": 100}]}))
        .await
        .assert_redirect();

    let written = lines(&owner).await?;
    assert_eq!(written.len(), 1);
    assert_eq!(written[0].kind, NotificationKind::KpiOffTarget);
    assert!(written[0].read_at.is_none());

    // With the reading gone there is nothing to score, so the line is old news.
    app.delete(route!(kpi_readings::destroy, &kpi, &reading)?)
        .acting_as(&actor)
        .await
        .assert_redirect();

    assert!(lines(&owner).await?[0].read_at.is_some());

    Ok(())
}

#[laravel::test]
async fn notif_b03_a_listener_run_twice_writes_one_line(app: Application) -> laravel::Result<()> {
    let actor = User::factory().create().await?;
    let (owner, person) = member("Amal Hassan").await?;
    let task = Task::factory().create().await?;
    let assigned = || TaskAssigned {
        task_id: task.id,
        owner_id: person.id,
        actor_id: actor.id,
    };

    app.listener(tell_the_new_owner, assigned()).await?;
    app.listener(tell_the_new_owner, assigned()).await?;

    assert_eq!(lines(&owner).await?.len(), 1);

    Ok(())
}
