use app::actions::settings;
use app::http::handlers::{google_sign_ins, home, sessions, sign_in_methods};
use app::models::{AuditEntry, User};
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
