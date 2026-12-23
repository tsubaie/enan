use app::actions::mail_settings::{self, Server};
use app::actions::notifications::emit;
use app::actions::{reminders, settings};
use app::http::handlers::{notification_settings, notifications, sessions, settings as setting_handler, tasks};
use app::models::{Notification, NotificationKind, NotificationSubject, Person, Task, User};
use app::notifications::Notified;
use laravel::model::create;
use laravel::notification;
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use serde_json::{Value, json};

const KINDS: [&str; 12] = [
    "task.assigned",
    "task.due_today",
    "task.overdue",
    "task.snooze_ended",
    "note.mentioned",
    "comment.mentioned",
    "kpi.off_target",
    "kpi.reading_due",
    "ai.model_retiring",
    "ai.budget_warning",
    "ai.budget_reached",
    "voice.ready",
];

async fn member(name: &'static str) -> laravel::Result<(User, Person)> {
    let user = User::factory().create().await?;
    let person = create!(Person::factory().named(name).assignable() { user_id: user.id }).await?;

    Ok((user, person))
}

/// Every kind in the app; only `emailed` by email; `hidden` kept out of the app.
fn channels(emailed: &[&str], hidden: &[&str]) -> Value {
    Value::Object(
        KINDS
            .iter()
            .map(|kind| {
                let channels = json!({ "in_app": !hidden.contains(kind), "email": emailed.contains(kind) });

                ((*kind).to_owned(), channels)
            })
            .collect(),
    )
}

async fn choose(emailed: &[&str], hidden: &[&str]) -> laravel::Result<()> {
    settings::write(None, "notifications.channels", &channels(emailed, hidden)).await
}

async fn assign(app: &Application, actor: &User, task: &Task, revision: i64, owner: &Person) {
    app.patch(route!(tasks::update, task).unwrap())
        .acting_as(actor)
        .json(json!({"revision": revision, "owner_id": owner.id}))
        .await
        .assert_redirect();
}

#[laravel::test]
async fn notif_b31_the_notifications_page_is_an_administrators(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;
    let admin = User::factory().admin().create().await?;

    app.get(route!(notification_settings::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.get(route!(notification_settings::show)?)
        .acting_as(&member)
        .await
        .assert_status(403);
    app.patch(route!(setting_handler::update)?)
        .from("/")
        .acting_as(&member)
        .json(json!({ "key": "notifications.channels", "value": channels(&[], &[]) }))
        .await
        .assert_status(403);

    app.get(route!(notification_settings::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Notifications")
        .has("settings")
        .equals("mail_ready", true);

    Ok(())
}

#[laravel::test]
async fn notif_b30_every_kind_shows_in_the_app_and_only_what_asks_for_action_is_emailed(
    _app: Application,
) -> laravel::Result<()> {
    assert_eq!(
        settings::get("notifications.channels").await?,
        channels(&["task.assigned", "note.mentioned", "comment.mentioned"], &[]),
    );

    Ok(())
}

#[laravel::test]
async fn notif_b31_each_kind_names_both_channels_or_nothing_is_saved(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let save = async |value: Value| {
        app.patch(route!(setting_handler::update).unwrap())
            .from("/")
            .acting_as(&admin)
            .json(json!({ "key": "notifications.channels", "value": value }))
            .await
    };

    let mut missing_kind = channels(&[], &[]);
    missing_kind.as_object_mut().unwrap().remove("kpi.reading_due");
    let mut unknown_kind = channels(&[], &[]);
    unknown_kind["task.forgotten"] = json!({ "in_app": true, "email": true });
    let mut half = channels(&[], &[]);
    half["task.assigned"] = json!({ "email": true });
    let mut not_yes_or_no = channels(&[], &[]);
    not_yes_or_no["task.assigned"] = json!({ "in_app": true, "email": "yes" });

    for refused in [missing_kind, unknown_kind, half, not_yes_or_no, json!([])] {
        save(refused).await.assert_invalid(&["value"]);
    }

    save(channels(&["task.overdue"], &["kpi.reading_due"]))
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(
        settings::get("notifications.channels").await?,
        channels(&["task.overdue"], &["kpi.reading_due"]),
    );

    Ok(())
}

#[laravel::test]
async fn notif_b33_email_only_mentions_require_access_to_the_record(_app: Application) -> laravel::Result<()> {
    let notifications = notification::fake();
    let creator = User::factory().scoped().create().await?;
    let other = User::factory().scoped().create().await?;
    let task = create!(Task::factory() { created_by: creator.id }).await?;
    choose(&["comment.mentioned"], &["comment.mentioned"]).await?;

    app::actions::notifications::emit_to_users(
        None,
        NotificationKind::CommentMentioned,
        (NotificationSubject::Task, task.id),
        &[creator.id, other.id],
    )
    .await?;

    notifications.assert_sent_to::<Notified>(&creator);
    notifications.assert_not_sent_to::<Notified>(&other);

    Ok(())
}

#[laravel::test]
async fn notif_b33_a_new_line_of_an_emailed_kind_is_emailed_once(app: Application) -> laravel::Result<()> {
    let notifications = notification::fake();
    let actor = create!(User::factory() { name: "Noura" }).await?;
    let (owner, person) = member("Amal Hassan").await?;
    let (_, other) = member("Sara Ali").await?;
    let task = Task::factory().titled("Call the bank").create().await?;

    assign(&app, &actor, &task, 1, &person).await;
    // NOTIF-B03: given away and back while the line is unread, it is one line, and one email.
    assign(&app, &actor, &task, 2, &other).await;
    assign(&app, &actor, &task, 3, &person).await;

    // As the email's HTML writes it.
    let url = route!(tasks::index, view = "all", panel = task.id.to_string())?.replace('&', "&amp;");
    notifications.assert_sent_to_where::<Notified>(&owner, |sent| {
        sent.queued()
            && sent.notification().kind == NotificationKind::TaskAssigned
            && sent.mail().is_some_and(|email| {
                email.subject() == "Noura assigned you “Call the bank”"
                    && email
                        .html()
                        .is_some_and(|html| html.contains(&url) && html.contains(r#"dir="ltr""#))
            })
    });
    // The other member's line and email, then the owner's: one each.
    notifications.assert_sent_times::<Notified>(2);

    Ok(())
}

#[laravel::test]
async fn notif_b33_a_kind_that_is_not_emailed_only_shows_in_the_app(_app: Application) -> laravel::Result<()> {
    let notifications = notification::fake();
    let (user, person) = member("Amal Hassan").await?;
    let task = Task::factory().create().await?;

    emit(
        None,
        NotificationKind::TaskDueToday,
        (NotificationSubject::Task, task.id),
        &[person.id],
    )
    .await?;

    notifications.assert_not_sent_to::<Notified>(&user);
    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(user.id) & Notification::read_at.is_null())
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn notif_b33_a_member_is_emailed_in_their_own_language(_app: Application) -> laravel::Result<()> {
    let notifications = notification::fake();
    let (user, person) = member("Amal Hassan").await?;
    settings::set_preference(&user, "user.locale", Some(&json!("ar")))
        .await?
        .expect("Arabic is a language a member may choose");
    let task = Task::factory().titled("الاتصال بالبنك").create().await?;
    choose(&["task.overdue"], &[]).await?;

    emit(
        None,
        NotificationKind::TaskOverdue,
        (NotificationSubject::Task, task.id),
        &[person.id],
    )
    .await?;

    notifications.assert_sent_to_where::<Notified>(&user, |sent| {
        sent.mail().is_some_and(|email| {
            email.subject() == "متأخرة: الاتصال بالبنك"
                && email
                    .html()
                    .is_some_and(|html| html.contains(r#"lang="ar" dir="rtl""#) && html.contains("افتح المهمة"))
                && email.text().is_some_and(|text| text.contains("الاتصال بالبنك"))
        })
    });

    Ok(())
}

#[laravel::test]
async fn notif_b32_a_kind_kept_out_of_the_app_is_still_emailed_but_never_shown(
    app: Application,
) -> laravel::Result<()> {
    let notifications = notification::fake();
    let actor = User::factory().create().await?;
    let (owner, person) = member("Amal Hassan").await?;
    let task = Task::factory().create().await?;
    choose(&["task.assigned"], &["task.assigned"]).await?;

    assign(&app, &actor, &task, 1, &person).await;

    notifications.assert_sent_to::<Notified>(&owner);
    app.get(route!(notifications::index)?)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("feed.items", 0)
        .equals("feed.unread", 0);

    // Shown again once the kind is back in the app, as already read.
    choose(&[], &[]).await?;
    app.get(route!(notifications::index)?)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("feed.items", 1)
        .equals("feed.unread", 0);

    Ok(())
}

#[laravel::test]
async fn notif_b32_a_reminder_kept_out_of_the_app_is_still_sent_once(app: Application) -> laravel::Result<()> {
    app.travel_to(date(2026, 12, 8).at(10, 0, 0, 0).in_tz("UTC")?.timestamp());
    let notifications = notification::fake();
    let (owner, person) = member("Amal Hassan").await?;
    Task::factory()
        .owned_by(&person)
        .due(laravel::now().date())
        .create()
        .await?;
    choose(&["task.due_today"], &["task.due_today"]).await?;

    reminders::tasks().await?;
    reminders::tasks().await?;

    notifications.assert_sent_times::<Notified>(1);
    notifications.assert_sent_to::<Notified>(&owner);

    Ok(())
}

#[laravel::test]
async fn notif_b34_an_email_says_what_happened_who_did_it_and_to_what(app: Application) -> laravel::Result<()> {
    let notifications = notification::fake();
    let actor = create!(User::factory() { name: "Noura Alharbi" }).await?;
    let (owner, person) = member("Amal Hassan").await?;
    let task = Task::factory().titled("Call the bank").create().await?;

    assign(&app, &actor, &task, 1, &person).await;

    notifications.assert_sent_to_where::<Notified>(&owner, |sent| {
        sent.mail().is_some_and(|email| {
            let html = email.html().unwrap_or_default();
            let text = email.text().unwrap_or_default();

            // The kind, the record's name as the headline, who did it, the mark, and the inbox's preview line.
            html.contains("New task")
                && html.contains("<h1>Call the bank</h1>")
                && html.contains("Noura Alharbi assigned you a task")
                && html.contains("/mail/logo.png")
                && html.contains("display: none")
                && html.contains("It is yours now.")
                // The text body has no hidden preview line, and names the link once.
                && !text.contains("&zwnj;")
                && text.matches("/tasks?").count() == 1
        })
    });

    Ok(())
}

#[laravel::test]
async fn notif_b34_an_overdue_reminder_is_marked_in_red(_app: Application) -> laravel::Result<()> {
    let notifications = notification::fake();
    let (user, person) = member("Amal Hassan").await?;
    let task = Task::factory().titled("Call the bank").create().await?;
    choose(&["task.overdue"], &[]).await?;

    emit(
        None,
        NotificationKind::TaskOverdue,
        (NotificationSubject::Task, task.id),
        &[person.id],
    )
    .await?;

    notifications.assert_sent_to_where::<Notified>(&user, |sent| {
        sent.mail()
            .and_then(|email| email.html().map(str::to_owned))
            .is_some_and(|html| {
                html.contains("Overdue") && html.contains("#b42318") && html.contains("A task of yours is overdue")
            })
    });

    Ok(())
}

/// The workspace's own mailer and no server saved or given: no mail can go out.
fn without_mail() -> Application {
    app::testing::configure()
        .with_envs([("MAIL_MAILER", "workspace")])
        .create()
}

#[laravel::test(app = without_mail)]
async fn notif_b33_nothing_is_emailed_until_mail_is_set_up(app: Application) -> laravel::Result<()> {
    let notifications = notification::fake();
    let actor = User::factory().create().await?;
    let (owner, person) = member("Amal Hassan").await?;
    let task = Task::factory().create().await?;

    assign(&app, &actor, &task, 1, &person).await;

    notifications.assert_nothing_sent();
    let admin = User::factory().admin().create().await?;
    app.get(route!(notification_settings::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("mail_ready", false);
    assert_eq!(
        Notification::query()
            .filter(Notification::user_id.eq(owner.id))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test(app = without_mail)]
async fn notif_b33_a_saved_server_that_can_no_longer_be_read_sends_nothing(_app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    mail_settings::save(
        &admin,
        Server {
            host: "smtp.example.com".to_owned(),
            port: 587,
            username: "relay".to_owned(),
            password: Some("secret".to_owned()),
            from_address: "no-reply@example.com".to_owned(),
        },
    )
    .await?;
    assert!(mail_settings::can_send().await?);

    // What a password sealed with another application key looks like to this server.
    laravel::db::query!("UPDATE mail_settings SET password = 'not-sealed-with-this-key'")
        .update()
        .await?;

    assert!(!mail_settings::can_send().await?);

    Ok(())
}
