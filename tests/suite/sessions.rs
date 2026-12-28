use app::actions::settings;
use app::http::handlers::{home, login_codes, sessions};
use app::models::{AuditEntry, User};
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn the_sign_in_page_renders_with_its_messages(app: Application) -> laravel::Result<()> {
    // ADMIN-B01: a workspace with nobody in it is sent to setup, so the page needs a member to exist.
    User::factory().create().await?;

    app.get(route!(sessions::create)?)
        .header("accept-language", "ar")
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/Login")
        .equals("user", serde_json::Value::Null)
        .equals("messages.auth.codeTitle", "الدخول برمز")
        .has("messages.errors.rate_limited");

    Ok(())
}

#[laravel::test]
async fn a_signed_in_member_skips_the_sign_in_page(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(sessions::create)?)
        .acting_as(&user)
        .await
        .assert_redirect_to(route!(home::show)?);

    Ok(())
}

#[laravel::test]
async fn pages_know_who_is_signed_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(route!(home::show)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("user.email", user.email.as_str())
        .missing("user.password");

    Ok(())
}

#[laravel::test]
async fn signing_out_ends_the_session(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.delete(route!(sessions::destroy)?)
        .acting_as(&user)
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn the_code_page_renders(app: Application) -> laravel::Result<()> {
    // ADMIN-B01: a workspace with nobody in it is sent to setup, so the page needs a member to exist.
    User::factory().create().await?;

    app.get(route!(login_codes::create)?)
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/LoginCode");

    Ok(())
}

async fn member(email: &str) -> laravel::Result<User> {
    create!(User::factory() {
        email: email,
        password: "correct horse",
    })
    .await
}

async fn sign_in(app: &Application, email: &str, password: &str) -> laravel::Result<TestResponse> {
    Ok(app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", email), ("password", password)])
        .await)
}

#[laravel::test]
async fn a_member_signs_in_with_a_password(app: Application) -> laravel::Result<()> {
    let user = member("ada@example.com").await?;

    sign_in(&app, "Ada@Example.com", "correct horse")
        .await?
        .assert_redirect_to(route!(home::show)?)
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn a_wrong_password_and_an_unknown_email_answer_alike(app: Application) -> laravel::Result<()> {
    member("ada@example.com").await?;

    sign_in(&app, "ada@example.com", "wrong")
        .await?
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();
    sign_in(&app, "nobody@example.com", "wrong")
        .await?
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn failed_passwords_are_throttled(app: Application) -> laravel::Result<()> {
    let user = member("ada@example.com").await?;

    for _ in 0..5 {
        sign_in(&app, "ada@example.com", "wrong").await?;
    }

    sign_in(&app, "ada@example.com", "correct horse")
        .await?
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    app.travel(2.minutes());

    sign_in(&app, "ada@example.com", "correct horse")
        .await?
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn trying_many_addresses_from_one_place_is_throttled(app: Application) -> laravel::Result<()> {
    for n in 0..10 {
        sign_in(&app, &format!("person{n}@example.com"), "wrong").await?;
    }

    sign_in(&app, "person10@example.com", "wrong").await?.assert_status(429);

    Ok(())
}

#[laravel::test]
async fn failed_passwords_across_many_addresses_are_throttled_per_email(app: Application) -> laravel::Result<()> {
    let user = member("ada@example.com").await?;
    let login = route!(sessions::create)?;

    for n in 1..=20_u8 {
        app.post(route!(sessions::store)?)
            .from(&login)
            .with_ip([198, 51, 100, n])
            .form([("email", user.email.as_str()), ("password", "wrong")])
            .await
            .assert_redirect_back_with_errors(&["email"])
            .assert_guest();
    }

    // Even from a fresh IP with the right password, the per-email limit blocks the 21st try.
    app.post(route!(sessions::store)?)
        .from(&login)
        .with_ip([198, 51, 100, 21])
        .form([("email", user.email.as_str()), ("password", "correct horse")])
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn addresses_in_one_ipv6_network_share_the_sign_in_limit(app: Application) -> laravel::Result<()> {
    let user = member("ada@example.com").await?;
    let login = route!(sessions::create)?;

    for n in 1..=5_u16 {
        app.post(route!(sessions::store)?)
            .from(&login)
            .with_ip([0x2001, 0xdb8, 0, 0, 0, 0, 0, n])
            .form([("email", user.email.as_str()), ("password", "wrong")])
            .await
            .assert_redirect_back_with_errors(&["email"]);
    }

    app.post(route!(sessions::store)?)
        .from(&login)
        .with_ip([0x2001, 0xdb8, 0, 0, 0, 0, 0, 6])
        .form([("email", user.email.as_str()), ("password", "correct horse")])
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn four_failures_then_a_valid_password_signs_in_and_clears_the_limit(app: Application) -> laravel::Result<()> {
    let user = member("ada@example.com").await?;

    for _ in 0..4 {
        sign_in(&app, "ada@example.com", "wrong")
            .await?
            .assert_redirect_back_with_errors(&["email"])
            .assert_guest();
    }

    sign_in(&app, "ada@example.com", "correct horse")
        .await?
        .assert_redirect_to(route!(home::show)?)
        .assert_authenticated_as(&user);

    // ADMIN-B72: four failures and exactly one success.
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("session.sign_in_failed"))
            .count()
            .await?,
        4
    );
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("session.signed_in"))
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn framework_login_throttling_preserves_rate_limited_code_json_429_and_audit_counts(
    app: Application,
) -> laravel::Result<()> {
    let user = member("ada@example.com").await?;
    let store = route!(sessions::store)?;
    let login = route!(sessions::create)?;

    // Invalid credentials return 422 JSON with `credentials_wrong`.
    app.post(&store)
        .json(json!({ "email": user.email, "password": "wrong" }))
        .await
        .assert_status(422)
        .assert_json_path("errors.email.0", "credentials_wrong");

    for _ in 0..4 {
        sign_in(&app, &user.email, "wrong")
            .await?
            .assert_redirect_back_with_errors(&["email"]);
    }

    // The 6th attempt hits the framework's 5/min limit: JSON gets 429 with `rate_limited`,
    // distinct from 422 invalid credentials and from route-level 10/min throttling.
    app.post(&store)
        .json(json!({ "email": user.email, "password": "correct horse" }))
        .await
        .assert_status(429)
        .assert_json_path("errors.email.0", "rate_limited")
        .assert_guest();

    // Browser form receives the stable `rate_limited` key so Login.tsx renders localized text.
    let throttled = app
        .post(&store)
        .from(&login)
        .form([("email", user.email.as_str()), ("password", "correct horse")])
        .follow_redirects()
        .await;
    throttled.assert_inertia().equals("errors.email", "rate_limited");

    // ADMIN-B72: throttled attempts do not record duplicate failure entries.
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("session.sign_in_failed"))
            .count()
            .await?,
        5
    );

    // Route-level 10/min throttle returns 429 without the field-level `errors.email` validation map.
    for n in 0..3 {
        app.post(&store)
            .json(json!({ "email": format!("other{n}@example.com"), "password": "wrong" }))
            .await
            .assert_status(422);
    }
    let route_throttled = app
        .post(&store)
        .json(json!({ "email": "eleventh@example.com", "password": "wrong" }))
        .await;
    route_throttled.assert_status(429);
    assert!(route_throttled.json()["errors"]["email"].is_null());

    Ok(())
}

#[laravel::test]
async fn inactive_members_and_disabled_password_method_stay_generic_and_keep_email_budget(
    app: Application,
) -> laravel::Result<()> {
    let inactive = create!(User::factory().inactive() {
        email: "inactive@example.com",
        password: "correct horse",
    })
    .await?;
    let active = member("active@example.com").await?;
    let store = route!(sessions::store)?;

    // Inactive user with right password: generic `credentials_wrong`, guest, audited, consumes email budget.
    for n in 1..=20_u8 {
        app.post(&store)
            .with_ip([198, 51, 100, n])
            .json(json!({ "email": inactive.email, "password": "correct horse" }))
            .await
            .assert_status(422)
            .assert_json_path("errors.email.0", "credentials_wrong")
            .assert_guest();
    }
    app.post(&store)
        .with_ip([198, 51, 100, 21])
        .json(json!({ "email": inactive.email, "password": "correct horse" }))
        .await
        .assert_status(429)
        .assert_json_path("errors.email.0", "rate_limited")
        .assert_guest();

    // Disabled password method with right password: generic `credentials_wrong`, never signs in.
    settings::write(None, "auth.sign_in_methods", &json!(["code"])).await?;
    app.post(&store)
        .with_ip([203, 0, 113, 1])
        .json(json!({ "email": active.email, "password": "correct horse" }))
        .await
        .assert_status(422)
        .assert_json_path("errors.email.0", "credentials_wrong")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn concurrent_login_attempts_stay_within_the_framework_limit(app: Application) -> laravel::Result<()> {
    let user = member("concurrent@example.com").await?;
    let store = route!(sessions::store)?;
    let attempt = || {
        app.post(&store)
            .json(json!({ "email": user.email, "password": "wrong" }))
    };

    let responses = tokio::join!(
        attempt(),
        attempt(),
        attempt(),
        attempt(),
        attempt(),
        attempt(),
        attempt(),
        attempt(),
    );

    let mut invalid_count = 0;
    let mut throttled_count = 0;
    for response in [
        responses.0,
        responses.1,
        responses.2,
        responses.3,
        responses.4,
        responses.5,
        responses.6,
        responses.7,
    ] {
        match response.status().as_u16() {
            422 => invalid_count += 1,
            429 => throttled_count += 1,
            other => panic!("unexpected status {other}"),
        }
    }

    assert_eq!(invalid_count, 5);
    assert_eq!(throttled_count, 3);

    Ok(())
}

#[laravel::test]
async fn one_blocked_ip_cannot_exhaust_the_cross_network_email_budget(app: Application) -> laravel::Result<()> {
    let user = member("office@example.com").await?;
    let store = route!(sessions::store)?;
    let login = route!(sessions::create)?;

    // One noisy IP sends 20 requests across two minutes (10 valid-slot failures + 10 already-blocked retries).
    // Only the 10 attempts that passed per-IP throttling should count against the 20/15m cross-network budget.
    for round in 0..2 {
        if round > 0 {
            app.travel(65.seconds());
        }
        for _ in 0..5 {
            app.post(&store)
                .with_ip([198, 51, 100, 1])
                .json(json!({ "email": user.email, "password": "wrong" }))
                .await
                .assert_status(422);
        }
        for _ in 0..5 {
            app.post(&store)
                .with_ip([198, 51, 100, 1])
                .json(json!({ "email": user.email, "password": "wrong" }))
                .await
                .assert_status(429);
        }
    }

    // The legitimate user on another network can still sign in cleanly.
    app.post(&store)
        .from(&login)
        .with_ip([203, 0, 113, 9])
        .form([("email", user.email.as_str()), ("password", "correct horse")])
        .await
        .assert_redirect_to(route!(home::show)?)
        .assert_authenticated_as(&user);

    Ok(())
}
