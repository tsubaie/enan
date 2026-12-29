use app::actions::settings;
use app::http::handlers::{
    account, account_emails, account_other_sessions, account_passwords, account_preferences, account_sessions, home,
    sessions,
};
use app::models::{AuditEntry, LoginSession, Person, Role, Setting, User};
use laravel::auth::events::{OtherDevicesLoggedOut, PasswordUpdated};
use laravel::event;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

fn app_on_database_sessions() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

fn app_on_cookie_sessions() -> Application {
    app::testing::configure().with_env("SESSION_DRIVER", "cookie").create()
}

#[laravel::test]
async fn acct_b08_the_account_is_for_a_signed_in_member(app: Application) -> laravel::Result<()> {
    app.get(route!(account::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.patch(route!(account::update)?)
        .from("/")
        .form([("revision", "1"), ("name", "X")])
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.put(route!(account_passwords::update)?)
        .from("/")
        .await
        .assert_redirect_to(route!(sessions::create)?);

    Ok(())
}

#[laravel::test]
async fn acct_b05_the_page_shows_the_account_and_says_when_no_person_is_linked(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(account::show)?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("account/Index")
        .equals("account.email", user.email.as_str())
        .equals("account.role", "member")
        .missing("account.password")
        .equals("person", serde_json::Value::Null)
        .has_count("preferences", 4)
        .equals("preferences.0.key", "user.locale")
        .equals("preferences.0.value", serde_json::Value::Null);

    let mut person = Person::factory().named("Amal").create().await?;
    update!(person { user_id: user.id }).await?;

    app.get(route!(account::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("person.name", "Amal");

    Ok(())
}

#[laravel::test]
async fn acct_b01_the_name_saves_and_role_cannot_be_changed_here(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    // ACCT-I02: a role sent along is not part of the form, and changes nothing.
    app.patch(route!(account::update)?)
        .from("/")
        .acting_as(&user)
        .form([
            ("revision", "1"),
            ("name", "New Name"),
            ("role", "admin"),
            ("is_active", "false"),
        ])
        .await
        .assert_redirect_back_without_errors();

    let saved = User::find_or_fail(user.id).await?;
    assert_eq!(
        (saved.name.as_str(), saved.role, saved.is_active),
        ("New Name", Role::Member, true)
    );

    app.patch(route!(account::update)?)
        .from("/")
        .acting_as(&user)
        .form([("revision", "1"), ("name", "Stale")])
        .await
        .assert_redirect_back_with_errors(&["revision"]);
    app.patch(route!(account::update)?)
        .from("/")
        .acting_as(&saved)
        .form([("revision", "2"), ("name", "")])
        .await
        .assert_redirect_back_with_errors(&["name"]);

    Ok(())
}

#[laravel::test]
async fn acct_b01_changing_the_email_takes_the_current_password_and_a_free_address(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory()
        .state(|user, _| user.google_id("google-1"))
        .create()
        .await?;
    let other = User::factory().create().await?;
    let change = async |email: &str, current: &str| -> laravel::Result<TestResponse> {
        Ok(app
            .put(route!(account_emails::update)?)
            .from("/")
            .acting_as(&user)
            .form([("email", email), ("current", current)])
            .await)
    };

    change("new@example.com", "wrong")
        .await?
        .assert_redirect_back_with_errors(&["current"]);
    change(&other.email.to_uppercase(), "password")
        .await?
        .assert_redirect_back_with_errors(&["email"]);
    change("not-an-email", "password")
        .await?
        .assert_redirect_back_with_errors(&["email"]);
    assert_eq!(User::find_or_fail(user.id).await?.email, user.email);

    change("New@Example.com", "password")
        .await?
        .assert_redirect_back_without_errors();

    let saved = User::find_or_fail(user.id).await?;

    assert_eq!(saved.email, "new@example.com");
    // A changed email unlinks Google sign-in.
    assert_eq!(saved.google_id, None);

    Ok(())
}

#[laravel::test]
async fn acct_b02_changing_the_password_takes_the_current_one_and_keeps_this_session(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let change = async |current: &str, next: &str| -> laravel::Result<TestResponse> {
        Ok(app
            .put(route!(account_passwords::update)?)
            .from("/")
            .acting_as(&user)
            .form([("current", current), ("password", next)])
            .await)
    };

    change("wrong", "a brand new password")
        .await?
        .assert_redirect_back_with_errors(&["current"]);
    change("password", "short")
        .await?
        .assert_redirect_back_with_errors(&["password"]);

    LoginSession::factory().named("elsewhere").of(&user).create().await?;

    let response = app
        .put(route!(account_passwords::update)?)
        .from(&route!(account::show)?)
        .acting_as(&user)
        .form([("current", "password"), ("password", "a brand new password")])
        .follow_redirects()
        .await;

    response.assert_authenticated_as(&user);
    // Every other session is signed out, and the page is told how many.
    response
        .assert_inertia()
        .missing("errors.current")
        .flash("sessions_ended", 1);
    app.assert_database_missing("sessions", serde_json::json!({ "id": "elsewhere" }))
        .await;

    let saved = User::find_or_fail(user.id).await?;

    assert!(laravel::hash::check("a brand new password", &saved.password).await);

    Ok(())
}

#[laravel::test]
async fn acct_b02_five_wrong_current_passwords_close_the_check(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for _ in 0..5 {
        app.put(route!(account_passwords::update)?)
            .from("/")
            .acting_as(&user)
            .form([("current", "wrong"), ("password", "a brand new password")])
            .await
            .assert_redirect_back_with_errors(&["current"]);
    }

    // Even the right one is refused now, so a stolen session cannot guess its way in.
    app.put(route!(account_passwords::update)?)
        .from("/")
        .acting_as(&user)
        .form([("current", "password"), ("password", "a brand new password")])
        .await
        .assert_redirect_back_with_errors(&["current"]);
    assert!(laravel::hash::check("password", &User::find_or_fail(user.id).await?.password).await);

    Ok(())
}

#[laravel::test(app = app_on_database_sessions)]
async fn acct_b03_only_ones_own_other_sessions_can_be_ended(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    LoginSession::factory()
        .named("mine-elsewhere")
        .of(&user)
        .create()
        .await?;
    LoginSession::factory().named("theirs").of(&other).create().await?;

    // Sign in for real so the database session driver owns the active browser session.
    let browser = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    browser.assert_redirect_to(route!(home::show)?);

    let page = app.get(route!(account::show)?).with_cookies_from(&browser).await;
    page.assert_inertia().has_count("sessions", 2);
    let current_id = page.assert_inertia().page().props["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["current"] == true)
        .and_then(|row| row["id"].as_str())
        .expect("current session id")
        .to_owned();

    // ACCT-I01: another member's session and one's own current session are refused with 404.
    app.delete(route!(account_sessions::destroy, "theirs")?)
        .from("/")
        .with_cookies_from(&browser)
        .await
        .assert_not_found();
    app.delete(route!(account_sessions::destroy, &current_id)?)
        .from("/")
        .with_cookies_from(&browser)
        .await
        .assert_not_found();
    app.delete(route!(account_sessions::destroy, "mine-elsewhere")?)
        .from("/")
        .with_cookies_from(&browser)
        .await
        .assert_redirect_back_without_errors();

    LoginSession::factory().named("mine-again").of(&user).create().await?;
    app.delete(route!(account_other_sessions::destroy)?)
        .from("/")
        .with_cookies_from(&browser)
        .form([("current", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["current"]);
    let ended = app
        .delete(route!(account_other_sessions::destroy)?)
        .from("/")
        .with_cookies_from(&browser)
        .form([("current", "password")])
        .await;
    ended.assert_redirect_back_without_errors();

    let remaining_ids: Vec<String> = laravel::db::query!("SELECT id FROM sessions")
        .select()
        .await?
        .iter()
        .map(|row| row.try_get("id"))
        .collect::<Result<_, _>>()?;

    assert_eq!(remaining_ids.len(), 2);
    assert!(remaining_ids.contains(&"theirs".to_owned()));
    assert!(!remaining_ids.contains(&"mine-again".to_owned()));
    assert!(!remaining_ids.contains(&current_id));

    Ok(())
}

#[laravel::test(app = app_on_database_sessions)]
async fn acct_b03_sign_out_everywhere_else_invalidates_other_browser_without_password_updated_event(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let connected = crate::mcp_sign_in::connect(&user).await?;

    let browser_a = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    browser_a.assert_redirect_to(route!(home::show)?);

    let browser_b = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    browser_b.assert_redirect_to(route!(home::show)?);

    let other_browser = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", other.email.as_str()), ("password", "password")])
        .await;
    other_browser.assert_redirect_to(route!(home::show)?);

    let events = event::fake();

    let response = app
        .delete(route!(account_other_sessions::destroy)?)
        .from(&route!(account::show)?)
        .with_cookies_from(&browser_a)
        .form([("current", "password")])
        .await;
    response.assert_redirect_back_without_errors();

    events.assert_dispatched::<OtherDevicesLoggedOut<User>>();
    events.assert_not_dispatched::<PasswordUpdated<User>>();

    // Initiating browser keeps working and lists only its own rotated session.
    app.get(route!(account::show)?)
        .with_cookies_from(&response)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("sessions", 1)
        .equals("sessions.0.current", true);

    // Other browser for the same user is invalidated immediately.
    app.get(route!(account::show)?)
        .with_cookies_from(&browser_b)
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();

    // Another user's session is untouched.
    app.get(route!(account::show)?)
        .with_cookies_from(&other_browser)
        .await
        .assert_ok();

    // MCP-B11: ending other browser sessions leaves connected apps alone.
    assert!(
        app::actions::oauth::authenticate(&connected.access_token)
            .await?
            .is_some()
    );

    // Zero other sessions still succeeds cleanly.
    let again = app
        .delete(route!(account_other_sessions::destroy)?)
        .from(&route!(account::show)?)
        .with_cookies_from(&response)
        .form([("current", "password")])
        .await;
    again.assert_redirect_back_without_errors();
    app.get(route!(account::show)?)
        .with_cookies_from(&again)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("sessions", 1);

    Ok(())
}

#[laravel::test(app = app_on_database_sessions)]
async fn acct_b03_wrong_current_password_on_sign_out_elsewhere_audits_and_throttles(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let browser_a = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    let browser_b = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    for _ in 0..5 {
        app.delete(route!(account_other_sessions::destroy)?)
            .from(&route!(account::show)?)
            .with_cookies_from(&browser_a)
            .form([("current", "wrong")])
            .await
            .assert_redirect_back_with_errors(&["current"]);
    }

    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("session.sign_in_failed"))
            .count()
            .await?,
        5
    );

    // 6th attempt is blocked even with the right password and leaves the other browser signed in.
    app.delete(route!(account_other_sessions::destroy)?)
        .from(&route!(account::show)?)
        .with_cookies_from(&browser_a)
        .form([("current", "password")])
        .await
        .assert_redirect_back_with_errors(&["current"]);
    app.get(route!(account::show)?)
        .with_cookies_from(&browser_b)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test(app = app_on_database_sessions)]
async fn acct_b02_changing_password_on_database_sessions_counts_only_other_browsers(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let connected = crate::mcp_sign_in::connect(&user).await?;

    let browser_a = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    let browser_b = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    let events = event::fake();

    let changed = app
        .put(route!(account_passwords::update)?)
        .from(&route!(account::show)?)
        .with_cookies_from(&browser_a)
        .form([("current", "password"), ("password", "a brand new password")])
        .await;
    changed.assert_redirect_back_without_errors();

    events.assert_dispatched::<PasswordUpdated<User>>();
    events.assert_dispatched::<OtherDevicesLoggedOut<User>>();

    // Exactly 1 other browser ended (the rotated current session ID was NOT counted).
    app.get(route!(account::show)?)
        .with_cookies_from(&changed)
        .await
        .assert_ok()
        .assert_inertia()
        .flash("sessions_ended", 1)
        .has_count("sessions", 1)
        .equals("sessions.0.current", true);

    app.get(route!(account::show)?)
        .with_cookies_from(&browser_b)
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();

    // MCP-B11: self-service password change leaves connected apps alone.
    assert!(
        app::actions::oauth::authenticate(&connected.access_token)
            .await?
            .is_some()
    );

    Ok(())
}

#[laravel::test(app = app_on_cookie_sessions)]
async fn acct_b03_sign_out_everywhere_else_invalidates_other_browser_on_cookie_sessions(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let browser_a = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    let browser_b = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    let response = app
        .delete(route!(account_other_sessions::destroy)?)
        .from(&route!(account::show)?)
        .with_cookies_from(&browser_a)
        .form([("current", "password")])
        .await;
    response.assert_redirect_back_without_errors();

    app.get(route!(account::show)?)
        .with_cookies_from(&response)
        .await
        .assert_ok();
    app.get(route!(account::show)?)
        .with_cookies_from(&browser_b)
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();

    Ok(())
}

#[laravel::test(app = app_on_database_sessions)]
async fn acct_b03_ordinary_sign_out_keeps_other_devices_signed_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let browser_a = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;
    let browser_b = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", user.email.as_str()), ("password", "password")])
        .await;

    let logged_out = app
        .delete(route!(sessions::destroy)?)
        .with_cookies_from(&browser_a)
        .await;
    logged_out.assert_redirect_to(route!(sessions::create)?).assert_guest();

    app.get(route!(account::show)?)
        .with_cookies_from(&browser_b)
        .await
        .assert_ok();

    Ok(())
}

#[laravel::test]
async fn acct_b04_a_preference_is_the_members_own_and_clearing_it_removes_the_row(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let set = async |key: &str, value: Option<&str>| -> laravel::Result<TestResponse> {
        Ok(app
            .put(route!(account_preferences::update)?)
            .from("/")
            .acting_as(&user)
            .json(json!({ "key": key, "value": value }))
            .await)
    };

    set("user.theme", Some("neon")).await?.assert_invalid(&["value"]);
    // The account never writes a workspace setting.
    set("workspace.name", Some("Mine")).await?.assert_invalid(&["value"]);

    set("user.theme", Some("light"))
        .await?
        .assert_redirect_back_without_errors();
    set("user.locale", Some("ar"))
        .await?
        .assert_redirect_back_without_errors()
        .assert_cookie("locale", "ar");

    assert_eq!(
        Setting::query()
            .filter(Setting::owner.eq(user.id.to_string()))
            .count()
            .await?,
        2
    );
    assert_eq!(
        Setting::query()
            .filter(Setting::owner.eq(Setting::WORKSPACE))
            .count()
            .await?,
        0
    );
    // ACCT-B04: the theme is read on the server for every page.
    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_see(r#"class="light""#)
        .assert_inertia()
        .equals("theme", "light");

    // ACCT-I03: "workspace default" removes the row, so a later workspace change still reaches the member.
    set("user.theme", None).await?.assert_redirect_back_without_errors();
    assert_eq!(
        Setting::query()
            .filter(Setting::owner.eq(user.id.to_string()))
            .count()
            .await?,
        1
    );
    assert_eq!(settings::preferences(&user).await?.len(), 1);

    Ok(())
}
