use app::http::handlers::{home, login_codes, sessions};
use app::models::User;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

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
