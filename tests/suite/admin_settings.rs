use app::actions::settings;
use app::http::handlers::{
    account, account_preferences, home, note_settings, objectives, sessions, settings as handler, task_settings, tasks,
};
use app::models::{AuditEntry, Person, Setting, User};
use laravel::db;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

async fn save(app: &Application, user: &User, key: &str, value: serde_json::Value) -> laravel::Result<TestResponse> {
    Ok(app
        .patch(route!(handler::update)?)
        .from("/")
        .acting_as(user)
        .json(json!({ "key": key, "value": value }))
        .await)
}

#[laravel::test]
async fn admin_b07_settings_are_an_administrators(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;

    app.get(route!(handler::index)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    for page in [
        route!(handler::index)?,
        route!(task_settings::show)?,
        route!(note_settings::show)?,
        route!(objectives::index)?,
    ] {
        app.get(page).acting_as(&member).await.assert_status(403);
    }

    save(&app, &member, "workspace.name", json!("Mine"))
        .await?
        .assert_status(403);
    assert_eq!(Setting::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn admin_b07_the_page_shows_each_key_with_its_default(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get(route!(handler::index)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Settings")
        .equals("settings.0.key", "workspace.name")
        // An unsaved workspace name falls back to the test server’s APP_NAME.
        .equals("settings.0.value", "Laravel")
        .has("people")
        .equals("messages.admin.settings", "Workspace settings");

    Ok(())
}

#[laravel::test]
async fn admin_b07_a_setting_is_validated_saved_and_audited(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    save(&app, &admin, "workspace.name", json!("  Royal Court  "))
        .await?
        .assert_redirect_back_without_errors();
    save(&app, &admin, "retention.trash_days", json!(0))
        .await?
        .assert_redirect_back_without_errors();

    assert_eq!(settings::text("workspace.name").await?, "Royal Court");
    assert_eq!(settings::whole("retention.trash_days").await?, 0);
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("setting.updated"))
            .count()
            .await?,
        2
    );

    // The saved name is the one every page carries.
    app.get(route!(home::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("name", "Royal Court");

    Ok(())
}

#[laravel::test]
async fn admin_b07_an_unknown_key_or_a_wrong_value_is_refused(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    for (key, value) in [
        ("workspace.secret", json!("x")),
        ("workspace.name", json!("")),
        ("workspace.timezone", json!("Mars/Olympus")),
        ("workspace.default_locale", json!("fr")),
        ("workspace.wallpaper", json!("indigo")),
        ("workspace.palette", json!("neon")),
        ("workspace.accent", json!("red")),
        ("workspace.glow", json!(151)),
        ("workspace.glow", json!(-1)),
        ("retention.trash_days", json!(3651)),
        ("retention.backup_count", json!(-1)),
        ("tasks.default_view", json!("trash")),
        ("notes.default_type", json!("x".repeat(65))),
        (
            "notes.types",
            json!(vec![json!({ "id": "a", "labels": {}, "enabled": true }); 51]),
        ),
        (
            "notes.templates",
            json!([{ "id": "a", "labels": {}, "enabled": true, "body": { "en": "x".repeat(20_001) } }]),
        ),
        (
            "workspace.principal_person_id",
            json!(laravel::str::uuid7().to_string()),
        ),
    ] {
        save(&app, &admin, key, value).await?.assert_invalid(&["value"]);
    }

    assert_eq!(Setting::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn admin_b07_the_principal_must_be_a_person_who_is_not_in_the_trash(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let person = Person::factory().named("Amal").create().await?;
    let gone = Person::factory().named("Zaid").trashed().create().await?;

    save(
        &app,
        &admin,
        "workspace.principal_person_id",
        json!(gone.id.to_string()),
    )
    .await?
    .assert_invalid(&["value"]);
    save(
        &app,
        &admin,
        "workspace.principal_person_id",
        json!(person.id.to_string()),
    )
    .await?
    .assert_redirect_back_without_errors();

    assert_eq!(
        settings::text("workspace.principal_person_id").await?,
        person.id.to_string()
    );

    Ok(())
}

#[laravel::test]
async fn admin_b09_thresholds_keep_their_order(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let wrong = json!({ "higher": { "on": 0.8, "near": 0.9 }, "lower": { "on": 1.01, "near": 1.18 } });
    let right = json!({ "higher": { "on": 0.95, "near": 0.8 }, "lower": { "on": 1.05, "near": 1.2 } });

    save(&app, &admin, "kpis.status_thresholds", wrong)
        .await?
        .assert_invalid(&["value"]);
    save(&app, &admin, "kpis.status_thresholds", right.clone())
        .await?
        .assert_redirect_back_without_errors();

    assert_eq!(settings::get("kpis.status_thresholds").await?, right);

    app.get(route!(objectives::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("admin/Objectives");

    Ok(())
}

#[laravel::test]
async fn admin_b08_note_types_and_templates_are_stored(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let types = json!([{ "id": "decision", "labels": { "en": "Decision", "ar": "قرار" }, "enabled": true }]);
    let templates = json!([{
        "id": "minutes", "labels": { "en": "Minutes" }, "enabled": false, "body": { "en": "## Agenda" },
    }]);

    save(&app, &admin, "notes.types", types.clone())
        .await?
        .assert_redirect_back_without_errors();
    save(&app, &admin, "notes.templates", templates.clone())
        .await?
        .assert_redirect_back_without_errors();
    save(
        &app,
        &admin,
        "notes.types",
        json!([{ "id": "", "labels": {}, "enabled": true }]),
    )
    .await?
    .assert_invalid(&["value"]);

    assert_eq!(settings::get("notes.types").await?, types);
    assert_eq!(settings::get("notes.templates").await?, templates);

    // A list can be long, so the log names the setting without copying it.
    let entries = AuditEntry::query()
        .filter(AuditEntry::action.eq("setting.updated"))
        .get()
        .await?;
    assert_eq!(entries.len(), 2);
    assert!(entries.iter().all(|entry| {
        entry
            .details
            .as_ref()
            .is_some_and(|details| details.get("value").is_none())
    }));

    // A text left empty reaches the server as null, and a template just added has no body yet.
    let blank = json!([{ "id": "blank", "labels": { "en": "Blank", "ar": "" }, "enabled": true, "body": { "en": "", "ar": "" } }]);
    save(&app, &admin, "notes.templates", blank)
        .await?
        .assert_redirect_back_without_errors();
    assert_eq!(
        settings::get("notes.templates").await?,
        json!([{ "id": "blank", "labels": { "en": "Blank", "ar": null }, "enabled": true, "body": { "en": null, "ar": null } }])
    );

    app.get(route!(note_settings::show)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .component("admin/Notes");

    Ok(())
}

#[laravel::test]
async fn admin_b07_the_tasks_default_view_is_the_one_the_list_opens_on(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    save(&app, &admin, "tasks.default_view", json!("inbox"))
        .await?
        .assert_redirect_back_without_errors();

    app.get(route!(tasks::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("filters.view", "inbox");

    Ok(())
}

#[laravel::test]
async fn admin_b07_with_no_view_chosen_the_list_opens_on_the_one_worked_out(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let opens_on = async |view: &str| -> laravel::Result<()> {
        app.get(route!(tasks::index)?)
            .acting_as(&admin)
            .await
            .assert_inertia()
            .equals("filters.view", view);

        Ok(())
    };

    // Nothing is due, so the list opens on the next actions; "today" is not a saved default.
    opens_on("next").await?;
    assert_eq!(settings::get("tasks.default_view").await?, json!(null));

    save(&app, &admin, "tasks.default_view", json!("inbox"))
        .await?
        .assert_redirect_back_without_errors();
    opens_on("inbox").await?;

    // Reset to default hands the choice back.
    save(&app, &admin, "tasks.default_view", json!(null))
        .await?
        .assert_redirect_back_without_errors();
    opens_on("next").await?;

    Ok(())
}

fn with_server_settings() -> Application {
    app::testing::configure()
        .with_envs([("APP_NAME", "Acme"), ("WORKSPACE_TIMEZONE", "Asia/Riyadh")])
        .create()
}

#[laravel::test(app = with_server_settings)]
async fn admin_b07_an_unsaved_name_and_time_zone_are_the_servers_own(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    assert_eq!(settings::text("workspace.name").await?, "Acme");
    assert_eq!(settings::text("workspace.timezone").await?, "Asia/Riyadh");

    // 22:30 UTC is already tomorrow in Riyadh: the audit page's zone and its "today" agree.
    app.travel_to("2026-12-05T22:30:00Z".parse::<laravel::time::Timestamp>()?);
    app.get(route!(app::http::handlers::audit_entries::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("timezone", "Asia/Riyadh")
        .equals("today", "2026-12-06");

    Ok(())
}

#[laravel::test]
async fn admin_b42_every_page_carries_the_chosen_wallpaper(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    save(&app, &admin, "workspace.wallpaper", json!("copper"))
        .await?
        .assert_redirect_back_without_errors();

    app.get(route!(home::show)?)
        .acting_as(&admin)
        .await
        .assert_see(r#"data-wallpaper="copper""#)
        .assert_inertia()
        .equals("wallpaper", "copper");

    Ok(())
}

#[laravel::test]
async fn admin_b80_every_page_carries_the_chosen_colours_and_glow(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    for (key, value) in [
        ("workspace.palette", json!("classic")),
        ("workspace.accent", json!("teal")),
        ("workspace.glow", json!(40)),
    ] {
        save(&app, &admin, key, value)
            .await?
            .assert_redirect_back_without_errors();
    }

    // The sign-in page too, before anyone is known.
    app.get(route!(app::http::handlers::sessions::create)?)
        .await
        .assert_see(r#"data-palette="classic" data-accent="teal" style="--glow: 0.4""#)
        .assert_inertia()
        .equals("palette", "classic")
        .equals("accent", "teal")
        .equals("glow", 40);

    Ok(())
}

#[laravel::test]
async fn admin_b07_the_workspace_time_zone_decides_what_today_is(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    // 22:30 UTC is already tomorrow in Riyadh.
    app.travel_to("2026-12-05T22:30:00Z".parse::<laravel::time::Timestamp>()?);
    save(&app, &admin, "workspace.timezone", json!("Asia/Riyadh"))
        .await?
        .assert_redirect_back_without_errors();

    app.get(route!(app::http::handlers::audit_entries::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("today", "2026-12-06");

    Ok(())
}

#[laravel::test]
async fn admin_b09_the_scorecard_reads_the_saved_thresholds(_app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let saved = serde_json::json!({ "higher": { "on": 0.9, "near": 0.7 }, "lower": { "on": 1.1, "near": 1.3 } });

    assert_eq!(
        app::actions::kpis::thresholds().await?,
        app::support::kpis::Thresholds::default()
    );

    app::actions::settings::update(&admin, "kpis.status_thresholds", &saved)
        .await?
        .map_err(|_| laravel::Error::msg("the thresholds were refused"))?;

    let read = app::actions::kpis::thresholds().await?;

    assert_eq!(
        (
            read.higher.on.to_string(),
            read.higher.near.to_string(),
            read.lower.on.to_string(),
            read.lower.near.to_string(),
        ),
        ("0.9".to_owned(), "0.7".to_owned(), "1.1".to_owned(), "1.3".to_owned(),)
    );

    Ok(())
}

#[laravel::test]
async fn admin_b07_a_saved_value_that_no_longer_parses_reads_as_the_default(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    save(&app, &admin, "workspace.timezone", json!("Asia/Riyadh"))
        .await?
        .assert_redirect_back_without_errors();
    save(
        &app,
        &admin,
        "kpis.status_thresholds",
        json!({ "higher": { "on": 0.9, "near": 0.7 }, "lower": { "on": 1.1, "near": 1.3 } }),
    )
    .await?
    .assert_redirect_back_without_errors();

    // What a zone the server no longer knows, and thresholds that are not two bands, look like in the table.
    laravel::db::query!(r#"UPDATE settings SET value = '"Mars/Olympus"' WHERE key = 'workspace.timezone'"#)
        .update()
        .await?;
    laravel::db::query!(r#"UPDATE settings SET value = '"high"' WHERE key = 'kpis.status_thresholds'"#)
        .update()
        .await?;

    // Pages that ask what today is still open, on the server's own zone.
    app.get(route!(tasks::index)?).acting_as(&admin).await.assert_ok();
    assert_ne!(settings::text("workspace.timezone").await?, "Mars/Olympus");
    assert_eq!(
        app::actions::kpis::thresholds().await?,
        app::support::kpis::Thresholds::default()
    );

    Ok(())
}

#[laravel::test]
async fn admin_b07_numerals_setting_is_shared_and_overridable_per_member(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get(route!(tasks::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("numerals", "western");

    save(&app, &admin, "workspace.arabic_numerals", json!(true))
        .await?
        .assert_redirect_back_without_errors();

    app.get(route!(tasks::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("numerals", "arabic");

    app.put(route!(account_preferences::update)?)
        .from(&route!(account::show)?)
        .acting_as(&admin)
        .json(json!({ "key": "user.numerals", "value": "western" }))
        .await
        .assert_redirect_back_without_errors();

    app.get(route!(tasks::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("numerals", "western");

    Ok(())
}

#[laravel::test]
async fn admin_b07_a_saved_setting_reaches_the_next_read_once_committed(_app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let timezone = async || settings::text("workspace.timezone").await;

    settings::write(Some(&admin), "workspace.timezone", &json!("UTC")).await?;
    assert_eq!(timezone().await?, "UTC");

    // A row changed behind the cache's back is not seen: reads come from the cache.
    Setting::query()
        .filter(Setting::owner.eq(Setting::WORKSPACE) & Setting::key.eq("workspace.timezone"))
        .update()
        .value(json!("Europe/London"))
        .await?;
    assert_eq!(timezone().await?, "UTC");

    db::transaction(async |_| {
        settings::write(Some(&admin), "workspace.timezone", &json!("Asia/Riyadh")).await?;
        assert_eq!(timezone().await?, "UTC");

        Ok(())
    })
    .await?;
    assert_eq!(timezone().await?, "Asia/Riyadh");

    let rolled_back: laravel::Result<()> = db::transaction(async |_| {
        settings::write(Some(&admin), "workspace.timezone", &json!("Africa/Cairo")).await?;

        Err(laravel::Error::msg("rolled back"))
    })
    .await;
    assert!(rolled_back.is_err());
    assert_eq!(timezone().await?, "Asia/Riyadh");

    Ok(())
}
