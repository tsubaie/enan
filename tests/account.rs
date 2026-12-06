use app::actions::settings;
use app::http::handlers::{
    account, account_emails, account_other_sessions, account_passwords, account_preferences, account_sessions, home,
    sessions,
};
use app::models::{Person, Role, Setting, User};
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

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

    let (owner, now) = (user.id.to_string(), laravel::now().timestamp());

    laravel::db::query!(
        "INSERT INTO sessions (id, user_id, ip_address, user_agent, payload, last_activity)
         VALUES ('elsewhere', {owner}, '10.0.0.1', 'Firefox', '', {now})"
    )
    .insert()
    .await?;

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

#[laravel::test]
async fn acct_b03_only_ones_own_other_sessions_can_be_ended(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other = User::factory().create().await?;
    let row = async |id: &str, owner: &User| -> laravel::Result<()> {
        let (owner, now) = (owner.id.to_string(), laravel::now().timestamp());

        laravel::db::query!(
            "INSERT INTO sessions (id, user_id, ip_address, user_agent, payload, last_activity)
             VALUES ({id}, {owner}, '10.0.0.1', 'Firefox', '', {now})"
        )
        .insert()
        .await?;

        Ok(())
    };

    row("mine-elsewhere", &user).await?;
    row("theirs", &other).await?;

    app.get(route!(account::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("sessions", 1)
        .equals("sessions.0.id", "mine-elsewhere")
        .equals("sessions.0.current", false);

    // ACCT-I01: another member's session is not found, whatever id is sent.
    app.delete(route!(account_sessions::destroy, "theirs")?)
        .from("/")
        .acting_as(&user)
        .await
        .assert_not_found();
    app.delete(route!(account_sessions::destroy, "mine-elsewhere")?)
        .from("/")
        .acting_as(&user)
        .await
        .assert_redirect_back_without_errors();

    row("mine-again", &user).await?;
    app.delete(route!(account_other_sessions::destroy)?)
        .from("/")
        .acting_as(&user)
        .form([("current", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["current"]);
    app.delete(route!(account_other_sessions::destroy)?)
        .from("/")
        .acting_as(&user)
        .form([("current", "password")])
        .await
        .assert_redirect_back_without_errors();

    let left: Vec<String> = laravel::db::query!("SELECT id FROM sessions")
        .select()
        .await?
        .iter()
        .map(|row| row.try_get("id"))
        .collect::<Result<_, _>>()?;

    assert_eq!(left, ["theirs"]);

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
