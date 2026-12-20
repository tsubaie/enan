use app::actions::{settings, sign_in_methods as sign_in_actions};
use app::http::handlers::{exports, google_settings, google_sign_ins, home, sessions, sign_in_methods};
use app::models::{AuditEntry, GoogleSettings, User};
use laravel::auth::social::{self, Provider};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

async fn choose(app: &Application, user: &User, methods: &[&str]) -> laravel::Result<TestResponse> {
    Ok(app
        .put(route!(sign_in_methods::update)?)
        .from("/")
        .acting_as(user)
        .json(json!({ "methods": methods }))
        .await)
}

#[laravel::test]
async fn admin_b64_the_ways_in_are_an_administrators(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;

    app.get(route!(sign_in_methods::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.get(route!(sign_in_methods::show)?)
        .acting_as(&member)
        .await
        .assert_status(403);
    choose(&app, &member, &["password"]).await?.assert_status(403);

    Ok(())
}

#[laravel::test]
async fn admin_b64_the_page_says_what_is_chosen_and_what_can_be_served(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get(route!(sign_in_methods::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/SignIn")
        .equals("methods.available.password", true)
        .equals("methods.available.code", true)
        .equals("methods.available.google", false)
        // ADMIN-B76: the framework has no passkeys, so they are never servable.
        .equals("methods.available.passkey", false)
        .equals("methods.enabled", json!(["password", "code"]));

    Ok(())
}

#[laravel::test]
async fn admin_b64_at_least_one_servable_way_in_must_be_chosen(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    choose(&app, &admin, &[]).await?.assert_invalid(&["methods"]);
    choose(&app, &admin, &["smoke-signal"])
        .await?
        .assert_invalid(&["methods"]);
    // A way in the server cannot serve cannot be switched on.
    choose(&app, &admin, &["password", "passkey"])
        .await?
        .assert_invalid(&["methods"]);
    choose(&app, &admin, &["code"])
        .await?
        .assert_redirect_back_without_errors();

    assert_eq!(settings::get("auth.sign_in_methods").await?, json!(["code"]));

    Ok(())
}

#[laravel::test]
async fn admin_b64_the_login_page_offers_only_what_is_on_and_a_method_off_is_refused(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    choose(&app, &admin, &["code"]).await?;

    app.get(route!(sessions::create)?)
        .await
        .assert_inertia()
        .equals("methods", json!(["code"]));
    app.post(route!(sessions::store)?)
        .from("/")
        .form([("email", admin.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn admin_b72_sign_ins_and_failures_are_audited(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post(route!(sessions::store)?)
        .from("/")
        .form([("email", user.email.as_str()), ("password", "wrong")])
        .await
        .assert_redirect_back_with_errors(&["email"]);
    app.post(route!(sessions::store)?)
        .from("/")
        .form([("email", user.email.as_str()), ("password", "password")])
        .await
        .assert_redirect_to(route!(home::show)?);

    let failed = AuditEntry::first_where(AuditEntry::action.eq("session.sign_in_failed"))
        .await?
        .expect("the failure");
    let signed_in = AuditEntry::first_where(AuditEntry::action.eq("session.signed_in"))
        .await?
        .expect("the sign-in");

    // A failure names the email that was tried, never a member.
    assert_eq!(failed.actor_id, None);
    assert_eq!(
        failed.details,
        Some(json!({ "method": "password", "email": user.email }))
    );
    assert_eq!(signed_in.actor_id, Some(user.id));

    Ok(())
}

#[laravel::test]
async fn admin_b65_google_is_not_served_without_a_client(app: Application) -> laravel::Result<()> {
    User::factory().create().await?;

    app.get(route!(google_sign_ins::create)?).await.assert_not_found();
    app.get(route!(google_sign_ins::show)?).await.assert_not_found();

    Ok(())
}

// Obvious fakes: the server's Google client, so the method is served and the handler's rules run.
fn with_google_client() -> Application {
    app::testing::configure()
        .with_env("GOOGLE_CLIENT_ID", "fake-google-client-id")
        .with_env("GOOGLE_CLIENT_SECRET", "fake-google-client-secret")
        .create()
}

#[laravel::test(app = with_google_client)]
async fn admin_b64_google_is_refused_while_the_method_is_off(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;
    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-1").verified_email(member.email.as_str()),
    );

    settings::write(None, "auth.sign_in_methods", &json!(["password"])).await?;

    app.get(route!(google_sign_ins::create)?).await.assert_not_found();
    app.get(route!(google_sign_ins::show)?)
        .await
        .assert_not_found()
        .assert_guest();

    Ok(())
}

#[laravel::test(app = with_google_client)]
async fn admin_b65_google_never_makes_an_account(app: Application) -> laravel::Result<()> {
    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-1").verified_email("stranger@example.com"),
    );

    User::factory().create().await?;
    app.get(route!(google_sign_ins::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();

    assert_eq!(User::query().count().await?, 1);

    Ok(())
}

#[laravel::test(app = with_google_client)]
async fn admin_b65_google_signs_in_the_member_whose_verified_email_matches(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;

    {
        let _social = social::fake().with(
            Provider::GOOGLE,
            social::User::fake("google-1").verified_email(member.email.to_uppercase()),
        );

        app.get(route!(google_sign_ins::show)?)
            .await
            .assert_redirect_to(route!(home::show)?)
            .assert_authenticated_as(&member);
    }

    // From then on the member is known by the Google account, whatever address it carries.
    app.assert_database_has("users", json!({ "id": member.id.to_string(), "google_id": "google-1" }))
        .await;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-1").verified_email("moved@example.com"),
    );

    app.get(route!(google_sign_ins::show)?)
        .await
        .assert_authenticated_as(&member);

    Ok(())
}

#[laravel::test(app = with_google_client)]
async fn admin_b65_google_refuses_an_unverified_email_and_a_deactivated_member(
    app: Application,
) -> laravel::Result<()> {
    let member = User::factory().create().await?;
    let inactive = User::factory().inactive().create().await?;

    {
        // An address Google did not verify could be anyone's.
        let _social = social::fake().with(
            Provider::GOOGLE,
            social::User::fake("google-1").unverified_email(member.email.as_str()),
        );

        app.get(route!(google_sign_ins::show)?)
            .await
            .assert_redirect_to(route!(sessions::create)?)
            .assert_guest();
    }
    app.assert_database_has("users", json!({ "id": member.id.to_string(), "google_id": null }))
        .await;

    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-2").verified_email(inactive.email.as_str()),
    );

    app.get(route!(google_sign_ins::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();
    app.assert_database_has("users", json!({ "id": inactive.id.to_string(), "google_id": null }))
        .await;

    Ok(())
}

#[laravel::test(app = with_google_client)]
async fn admin_b65_google_does_not_overwrite_an_existing_google_link(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;

    {
        let _social = social::fake().with(
            Provider::GOOGLE,
            social::User::fake("google-1").verified_email(member.email.as_str()),
        );

        app.get(route!(google_sign_ins::show)?)
            .await
            .assert_authenticated_as(&member);
    }

    // Another Google account presenting the same verified email cannot replace the link.
    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-2").verified_email(member.email.as_str()),
    );

    app.get(route!(google_sign_ins::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();
    app.assert_database_has("users", json!({ "id": member.id.to_string(), "google_id": "google-1" }))
        .await;

    Ok(())
}

#[laravel::test]
async fn admin_b65_google_client_settings_are_an_administrators(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;

    app.put(route!(google_settings::update)?)
        .from("/")
        .form([("client_id", "saved-id"), ("client_secret", "saved-secret")])
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&member)
        .form([("client_id", "saved-id"), ("client_secret", "saved-secret")])
        .await
        .assert_status(403);
    app.delete(route!(google_settings::destroy)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);

    assert_eq!(GoogleSettings::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn admin_b65_saved_google_client_is_encrypted_wired_dynamically_and_never_leaked(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    // Saving without a secret when none exists is refused, as is a client ID with whitespace.
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("client_id", "saved-client-id")])
        .await
        .assert_redirect_back_with_errors(&["client_secret"]);
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("client_id", "has spaces"), ("client_secret", "saved-google-secret")])
        .await
        .assert_redirect_back_with_errors(&["client_id"]);
    assert_eq!(GoogleSettings::query().count().await?, 0);

    // Save valid client credentials from Administration (no GOOGLE_CLIENT_* env vars set).
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("client_id", "saved-client-id.apps.googleusercontent.com"),
            ("client_secret", "saved-google-secret"),
        ])
        .await
        .assert_redirect_back_without_errors();

    // The secret column holds ciphertext, never plaintext.
    let stored: String = laravel::db::query!("SELECT client_secret FROM google_settings")
        .scalar()
        .await?
        .expect("a stored client secret");
    assert!(!stored.contains("saved-google-secret"));

    // The Sign-in page exposes source/client_id/has_secret and never the secret.
    app.get(route!(sign_in_methods::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("saved-google-secret")
        .assert_inertia()
        .component("admin/SignIn")
        .equals("methods.available.google", true)
        .equals("google.source", "saved")
        .equals("google.client_id", "saved-client-id.apps.googleusercontent.com")
        .equals("google.has_secret", true)
        .missing("google.client_secret");

    // Audited without the secret.
    let entry = AuditEntry::first_where(AuditEntry::action.eq("google_settings.saved"))
        .await?
        .expect("the audit entry");
    let details = entry.details.unwrap_or_default().to_string();
    assert!(details.contains("saved-client-id.apps.googleusercontent.com"));
    assert!(!details.contains("saved-google-secret"));

    // Workspace export never contains the Google client secret.
    let export = app.get(route!(exports::show)?).acting_as(&admin).await;
    export.assert_ok();
    assert!(
        !String::from_utf8_lossy(export.bytes()).contains("saved-google-secret"),
        "workspace export must not contain the Google client secret"
    );

    // Enable Google sign-in and verify the real redirect URL uses the saved client_id dynamically.
    choose(&app, &admin, &["password", "google"])
        .await?
        .assert_redirect_back_without_errors();

    let redirect = app.get(route!(google_sign_ins::create)?).await;
    redirect.assert_status(302);
    let location = redirect.header("location").expect("redirect location");
    assert!(location.starts_with("https://accounts.google.com/"));
    assert!(location.contains("client_id=saved-client-id.apps.googleusercontent.com"));

    // Callback also works with the dynamically saved client and no env vars.
    let _social = social::fake().with(
        Provider::GOOGLE,
        social::User::fake("google-saved-1").verified_email(admin.email.as_str()),
    );
    app.get(route!(google_sign_ins::show)?)
        .await
        .assert_redirect_to(route!(home::show)?)
        .assert_authenticated_as(&admin);

    Ok(())
}

#[laravel::test]
async fn admin_b65_secret_is_kept_only_for_same_client_id_and_removal_clears_it(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("client_id", "client-a"), ("client_secret", "secret-a")])
        .await
        .assert_redirect_back_without_errors();

    // Re-saving the same client_id with an empty secret keeps the existing secret.
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("client_id", "client-a"), ("client_secret", "")])
        .await
        .assert_redirect_back_without_errors();
    let creds = sign_in_actions::google_credentials().await?.expect("kept credentials");
    assert_eq!(
        (creds.client_id.as_str(), creds.client_secret.as_str()),
        ("client-a", "secret-a")
    );

    // Changing client_id without a new secret is refused so a secret is never paired with another client.
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("client_id", "client-b"), ("client_secret", "")])
        .await
        .assert_redirect_back_with_errors(&["client_secret"]);

    // Removal clears the saved client and audits the change.
    app.delete(route!(google_settings::destroy)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(sign_in_actions::google_status().await?.source, "none");
    assert!(sign_in_actions::google_credentials().await?.is_none());
    assert!(
        AuditEntry::first_where(AuditEntry::action.eq("google_settings.removed"))
            .await?
            .is_some()
    );

    Ok(())
}

#[laravel::test(app = with_google_client)]
async fn admin_b65_saved_client_overrides_environment_and_env_secret_only_kept_for_same_id(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    // Initially reads from environment without exposing the secret.
    app.get(route!(sign_in_methods::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("fake-google-client-secret")
        .assert_inertia()
        .equals("google.source", "environment")
        .equals("google.client_id", "fake-google-client-id")
        .equals("google.has_secret", true);

    // Another client ID without a secret is never given the environment's secret.
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("client_id", "other-client-id")])
        .await
        .assert_redirect_back_with_errors(&["client_secret"]);

    // Same client ID with empty secret keeps the environment secret when saving to DB.
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("client_id", "fake-google-client-id")])
        .await
        .assert_redirect_back_without_errors();
    let creds = sign_in_actions::google_credentials().await?.expect("saved credentials");
    assert_eq!(creds.client_secret, "fake-google-client-secret");

    // Replacing with a brand-new client overrides the environment on redirect.
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("client_id", "override-client-id"),
            ("client_secret", "override-secret"),
        ])
        .await
        .assert_redirect_back_without_errors();

    let redirect = app.get(route!(google_sign_ins::create)?).await;
    redirect.assert_status(302);
    assert!(
        redirect
            .header("location")
            .expect("redirect location")
            .contains("client_id=override-client-id")
    );

    // Removing the saved client falls back to the environment client.
    app.delete(route!(google_settings::destroy)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(sign_in_actions::google_status().await?.source, "environment");

    Ok(())
}

#[laravel::test]
async fn admin_b65_unreadable_google_secret_keeps_page_open_and_can_be_replaced(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("client_id", "client-a"), ("client_secret", "secret-a")])
        .await
        .assert_redirect_back_without_errors();

    // Simulate APP_KEY rotation making the saved ciphertext unreadable.
    laravel::db::query!("UPDATE google_settings SET client_secret = 'not-sealed-with-this-key'")
        .update()
        .await?;

    // Page still opens and signals unreadable saved credentials; Google is no longer servable.
    app.get(route!(sign_in_methods::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("methods.available.google", false)
        .equals("google.source", "saved")
        .equals("google.client_id", serde_json::Value::Null)
        .equals("google.has_secret", false);
    app.get(route!(google_sign_ins::create)?).await.assert_not_found();

    // Trying to save without a secret is refused and does not delete the unreadable row.
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("client_id", "client-a")])
        .await
        .assert_redirect_back_with_errors(&["client_secret"]);
    assert_eq!(GoogleSettings::query().count().await?, 1);

    // Entering a new client ID and secret replaces the unreadable row cleanly.
    app.put(route!(google_settings::update)?)
        .from("/")
        .acting_as(&admin)
        .form([("client_id", "client-new"), ("client_secret", "secret-new")])
        .await
        .assert_redirect_back_without_errors();

    let creds = sign_in_actions::google_credentials().await?.expect("new credentials");
    assert_eq!(
        (creds.client_id.as_str(), creds.client_secret.as_str()),
        ("client-new", "secret-new")
    );
    assert_eq!(GoogleSettings::query().count().await?, 1);

    Ok(())
}
