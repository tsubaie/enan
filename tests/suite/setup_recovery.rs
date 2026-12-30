use app::actions::{recovery, settings, setup};
use app::http::handlers::{home, login_codes, recovery as recovery_page, sessions, workspace_setup};
use app::models::{Person, RecoveryToken, Role, User, WorkspaceSetup};
use app::support::digest::sha256;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const PASSWORD: &str = "a long enough password";

/// The setup token is only logged, so a test plants one it knows.
async fn token(value: &str) -> laravel::Result<()> {
    create!(WorkspaceSetup {
        token_hash: sha256(value),
    })
    .await?;

    Ok(())
}

fn form<'a>(token: &'a str, email: &'a str) -> [(&'a str, &'a str); 7] {
    [
        ("setup_token", token),
        ("name", "Amal Admin"),
        ("workspace_name", "Royal Court"),
        ("timezone", "Asia/Riyadh"),
        ("locale", "ar"),
        ("email", email),
        ("password", PASSWORD),
    ]
}

#[laravel::test]
async fn admin_b01_an_empty_workspace_is_sent_to_setup_and_a_token_is_made_once(
    app: Application,
) -> laravel::Result<()> {
    for page in [route!(sessions::create)?, route!(login_codes::create)?] {
        app.get(page).await.assert_redirect_to(route!(workspace_setup::create)?);
    }
    app.get(route!(workspace_setup::create)?)
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/Setup")
        .equals("messages.auth.languageArabic", "العربية");
    app.get(route!(workspace_setup::create)?).await.assert_ok();

    let rows = WorkspaceSetup::query().get().await?;

    // Kept only as a hash, and made once however often the page is asked for.
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].token_hash.as_deref().map(str::len), Some(64));

    Ok(())
}

#[laravel::test]
async fn admin_b01_setup_makes_the_first_administrator_and_the_workspace(app: Application) -> laravel::Result<()> {
    token("the-token").await?;

    app.post(route!(workspace_setup::store)?)
        .from("/")
        .form(form("a-wrong-token", "amal@example.com"))
        .await
        .assert_redirect_back_with_errors(&["setup_token"]);
    assert_eq!(User::query().count().await?, 0);

    let response = app
        .post(route!(workspace_setup::store)?)
        .from("/")
        .form(form("the-token", "Amal@Example.com"))
        .await;

    response.assert_redirect_to(route!(home::show)?);

    let admin = User::first_where(User::email.eq("amal@example.com"))
        .await?
        .expect("the administrator");

    response.assert_authenticated_as(&admin);
    assert_eq!(admin.role, Role::Admin);
    assert_eq!(settings::text("workspace.name").await?, "Royal Court");
    assert_eq!(settings::text("workspace.timezone").await?, "Asia/Riyadh");
    assert_eq!(settings::text("workspace.default_locale").await?, "ar");

    // With no principal named, the administrator is the principal and is linked to that person.
    let principal = Person::first_where(Person::user_id.eq(admin.id))
        .await?
        .expect("the person");
    assert_eq!(
        settings::text("workspace.principal_person_id").await?,
        principal.id.to_string()
    );

    Ok(())
}

#[laravel::test]
async fn admin_b01_setup_validates_its_fields(app: Application) -> laravel::Result<()> {
    token("the-token").await?;

    app.post(route!(workspace_setup::store)?)
        .from("/")
        .form([
            ("setup_token", "the-token"),
            ("name", ""),
            ("workspace_name", "W"),
            ("timezone", "UTC"),
            ("locale", "en"),
            ("email", "nope"),
            ("password", "short"),
        ])
        .await
        .assert_redirect_back_with_errors(&["name", "email", "password"]);

    let mut bad_zone = form("the-token", "amal@example.com");
    bad_zone[3] = ("timezone", "Mars/Olympus");
    app.post(route!(workspace_setup::store)?)
        .from("/")
        .form(bad_zone)
        .await
        .assert_redirect_back_with_errors(&["timezone"]);

    assert_eq!(User::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn admin_b01_setup_runs_once_and_the_same_submission_replays(app: Application) -> laravel::Result<()> {
    token("the-token").await?;

    let input = |email: &str| setup::Setup {
        setup_token: "the-token".to_owned(),
        name: "Amal".to_owned(),
        workspace_name: "Court".to_owned(),
        timezone: "UTC".to_owned(),
        locale: app::support::locale::Locale::En,
        principal_name: Some("The Principal".to_owned()),
        email: email.to_owned(),
        password: PASSWORD.into(),
    };

    let first = setup::complete(&input("amal@example.com")).await?.expect("set up");

    // The same submission inside the window answers as it did and makes nothing.
    let again = setup::complete(&input("amal@example.com")).await?.expect("replayed");
    assert_eq!(first.id, again.id);
    // A different one is refused, and so is the same one after the window.
    assert_eq!(
        setup::complete(&input("other@example.com")).await?.err(),
        Some("already_set_up")
    );
    app.travel(16.minutes());
    assert_eq!(
        setup::complete(&input("amal@example.com")).await?.err(),
        Some("already_set_up")
    );

    assert_eq!(User::query().count().await?, 1);
    // A principal named apart from the administrator is a person of their own.
    assert_eq!(Person::query().filter(Person::user_id.is_null()).count().await?, 1);

    // Once set up, the setup page is gone.
    app.get(route!(workspace_setup::create)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    Ok(())
}

#[laravel::test]
async fn admin_b02_recovery_does_not_exist_unless_the_operator_set_a_token(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get(route!(recovery_page::create)?).await.assert_not_found();
    app.post(route!(recovery_page::store)?)
        .from("/")
        .form([
            ("token", "anything"),
            ("email", admin.email.as_str()),
            ("password", PASSWORD),
        ])
        .await
        .assert_not_found();
    assert!(!recovery::is_offered());

    Ok(())
}

#[laravel::test]
async fn admin_b02_the_action_recovers_nothing_without_a_token(_app: Application) -> laravel::Result<()> {
    // The action's own rule: with no token configured there is nothing to recover with.
    assert_eq!(
        recovery::recover("t", "a@example.com", &PASSWORD.into()).await?,
        Err("not_found")
    );
    assert_eq!(RecoveryToken::query().count().await?, 0);

    Ok(())
}

// An obvious fake: the operator's token as a test's own application is given it.
const RECOVERY_TOKEN: &str = "fake-recovery-token-for-tests";

fn with_recovery_token() -> Application {
    app::testing::configure()
        .with_env("RECOVERY_TOKEN", RECOVERY_TOKEN)
        .create()
}

#[laravel::test(app = with_recovery_token)]
async fn admin_b01_recovery_in_an_empty_workspace_is_sent_to_setup(app: Application) -> laravel::Result<()> {
    app.get(route!(recovery_page::create)?)
        .await
        .assert_redirect_to(route!(workspace_setup::create)?);

    User::factory().admin().create().await?;
    app.get(route!(recovery_page::create)?).await.assert_ok();

    Ok(())
}

#[laravel::test(app = with_recovery_token)]
async fn admin_b02_recovery_resets_an_active_administrator_once(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    let inactive = User::factory().admin().inactive().create().await?;

    app::models::LoginSession::factory()
        .named("elsewhere")
        .of(&admin)
        .create()
        .await?;
    settings::write(None, "auth.sign_in_methods", &serde_json::json!(["code"])).await?;

    // A wrong token, a member and a deactivated administrator recover nothing.
    let password = PASSWORD.into();
    assert_eq!(
        recovery::recover("a-wrong-token", &admin.email, &password).await?,
        Err("forbidden")
    );
    for email in [&member.email, &inactive.email] {
        assert_eq!(
            recovery::recover(RECOVERY_TOKEN, email, &password).await?,
            Err("not_found")
        );
    }
    assert_eq!(RecoveryToken::query().count().await?, 0);
    assert!(laravel::hash::check("password", &User::find_or_fail(member.id).await?.password).await);

    let connected = crate::mcp_sign_in::connect(&admin).await?;
    laravel::auth::PersonalAccessToken::create(&admin, "iPhone").await?;
    app.post(route!(recovery_page::store)?)
        .from("/")
        .form([
            ("token", RECOVERY_TOKEN),
            ("email", admin.email.as_str()),
            ("password", PASSWORD),
        ])
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();
    // MOBILE-B11, MCP-B11: whoever had the account may have signed a phone in, or connected an app to it.
    assert!(laravel::auth::PersonalAccessToken::of(&admin).await?.is_empty());
    assert!(
        app::actions::oauth::authenticate(&connected.access_token)
            .await?
            .is_none()
    );

    // The new password is the administrator's, their sessions ended, and password sign-in is back on.
    assert!(laravel::hash::check(PASSWORD, &User::find_or_fail(admin.id).await?.password).await);
    app.assert_database_missing("sessions", serde_json::json!({ "id": "elsewhere" }))
        .await;
    assert_eq!(
        settings::get("auth.sign_in_methods").await?,
        serde_json::json!(["password", "code"])
    );

    // The token worked once: only its hash was kept, and it is refused from then on.
    assert_eq!(RecoveryToken::query().count().await?, 1);
    assert_eq!(
        recovery::recover(RECOVERY_TOKEN, &admin.email, &password).await?,
        Err("state")
    );

    // The database enforces uniqueness on token_hash so concurrent requests cannot reuse a token.
    let duplicate = laravel::model::create!(RecoveryToken {
        token_hash: app::support::digest::sha256(RECOVERY_TOKEN),
    })
    .await;
    assert!(duplicate.is_err_and(|error| laravel::db::is_unique_violation(&error)));

    Ok(())
}

#[laravel::test(app = with_recovery_token)]
async fn admin_b22_recovery_is_throttled_on_the_clients_address(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let attempt = async |token: &str| -> laravel::Result<TestResponse> {
        Ok(app
            .post(route!(recovery_page::store)?)
            .from("/")
            .form([
                ("token", token),
                ("email", admin.email.as_str()),
                ("password", PASSWORD),
            ])
            .await)
    };

    for _ in 0..5 {
        attempt("a-wrong-token")
            .await?
            .assert_redirect_back_with_errors(&["token"]);
    }

    // The sixth try in the window is refused even with the right token.
    attempt(RECOVERY_TOKEN)
        .await?
        .assert_redirect_back_with_errors(&["token"]);
    assert!(laravel::hash::check("password", &User::find_or_fail(admin.id).await?.password).await);
    assert_eq!(RecoveryToken::query().count().await?, 0);

    Ok(())
}

#[laravel::test(app = with_recovery_token)]
async fn admin_b22_recovery_is_throttled_across_an_ipv6_network(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let attempt = |token: &'static str, n: u16| {
        app.post(route!(recovery_page::store).expect("the recovery route"))
            .from("/")
            .with_ip([0x2001, 0xdb8, 0, 0, 0, 0, 0, n])
            .form([
                ("token", token),
                ("email", admin.email.as_str()),
                ("password", PASSWORD),
            ])
    };

    for n in 1..=5 {
        attempt("a-wrong-token", n)
            .await
            .assert_redirect_back_with_errors(&["token"]);
    }
    // A sixth address with the right token is still refused.
    attempt(RECOVERY_TOKEN, 6)
        .await
        .assert_redirect_back_with_errors(&["token"]);
    assert_eq!(RecoveryToken::query().count().await?, 0);

    Ok(())
}
