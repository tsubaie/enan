use app::actions::login_codes::{MAX_ATTEMPTS, MINUTES, attempts_key, code_key, request};
use app::http::handlers::{code_logins, home, login_codes, sessions};
use app::jobs::SendLoginCode;
use app::mail::LoginCode;
use app::models::User;
use app::support::locale::Locale;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{cache, mail, queue};

async fn request_code(app: &Application, email: &str) -> laravel::Result<TestResponse> {
    Ok(app
        .post(route!(login_codes::store)?)
        .from(&route!(login_codes::create)?)
        .form([("email", email)])
        .await)
}

async fn sign_in(app: &Application, email: &str, code: &str) -> laravel::Result<TestResponse> {
    Ok(app
        .post(route!(code_logins::store)?)
        .from(&route!(login_codes::create)?)
        .form([("email", email), ("code", code)])
        .await)
}

fn last_code(mail: &mail::MailFake) -> String {
    mail.queued::<LoginCode>()
        .last()
        .expect("a code was emailed")
        .mailable()
        .code
        .clone()
}

#[laravel::test]
async fn a_member_signs_in_with_an_emailed_code(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    request_code(&app, &user.email)
        .await?
        .assert_redirect_back_without_errors();

    let code = last_code(&mail);
    assert_eq!(code.len(), 6);
    assert!(code.chars().all(|c| c.is_ascii_digit()));
    mail.assert_queued_where::<LoginCode>(|queued| {
        queued.has_to(&user.email) && queued.html().is_some_and(|html| html.contains(&code))
    });

    sign_in(&app, &user.email, &code)
        .await?
        .assert_redirect_to(route!(home::show)?)
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn an_unknown_address_gets_the_same_answer_and_no_email(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    request_code(&app, "nobody@example.com")
        .await?
        .assert_redirect_back_without_errors();

    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn the_code_is_stored_only_as_a_hash(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    request_code(&app, &user.email).await?;

    let stored: String = cache::get(&code_key(&user.email)).await?.expect("a stored code");
    assert!(stored.starts_with("$2"));
    assert_ne!(stored, last_code(&mail));

    Ok(())
}

#[laravel::test]
async fn a_code_works_only_once(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    request_code(&app, &user.email).await?;
    let code = last_code(&mail);

    sign_in(&app, &user.email, &code).await?.assert_authenticated_as(&user);

    sign_in(&app, &user.email, &code)
        .await?
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_code_expires_after_ten_minutes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    request_code(&app, &user.email).await?;
    let code = last_code(&mail);

    app.travel(11.minutes());

    sign_in(&app, &user.email, &code)
        .await?
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn five_wrong_guesses_discard_the_code(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    request_code(&app, &user.email).await?;
    let code = last_code(&mail);
    let wrong = if code == "000000" { "111111" } else { "000000" };

    for _ in 0..5 {
        sign_in(&app, &user.email, wrong)
            .await?
            .assert_redirect_back_with_errors(&["code"]);
    }

    sign_in(&app, &user.email, &code)
        .await?
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_new_code_replaces_the_old_one(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    request_code(&app, &user.email).await?;
    let first = last_code(&mail);
    request_code(&app, &user.email).await?;
    let second = last_code(&mail);

    if first != second {
        sign_in(&app, &user.email, &first)
            .await?
            .assert_redirect_back_with_errors(&["code"]);
    }

    sign_in(&app, &user.email, &second)
        .await?
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn sending_codes_to_one_address_is_throttled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    for _ in 0..3 {
        request_code(&app, &user.email).await?.assert_redirect();
    }

    request_code(&app, &user.email)
        .await?
        .assert_redirect_back_with_errors(&["email"]);
    mail.assert_queued_times::<LoginCode>(3);

    app.travel(11.minutes());

    request_code(&app, &user.email).await?.assert_redirect();

    Ok(())
}

#[laravel::test]
async fn one_address_gets_ten_codes_a_day(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    for _ in 0..3 {
        request_code(&app, &user.email).await?.assert_redirect();
    }

    // Refused by the ten-minute limit: these send nothing and take nothing from the day.
    for _ in 0..4 {
        request_code(&app, &user.email)
            .await?
            .assert_redirect_back_with_errors(&["email"]);
    }

    for _ in 0..7 {
        app.travel(11.minutes());
        request_code(&app, &user.email).await?.assert_redirect();
    }

    app.travel(11.minutes());

    request_code(&app, &user.email)
        .await?
        .assert_redirect_back_with_errors(&["email"]);
    mail.assert_queued_times::<LoginCode>(10);

    Ok(())
}

#[laravel::test]
async fn guessing_from_one_address_is_throttled(app: Application) -> laravel::Result<()> {
    for _ in 0..10 {
        sign_in(&app, "someone@example.com", "000000").await?;
    }

    sign_in(&app, "someone@example.com", "000000").await?.assert_status(429);

    Ok(())
}

#[laravel::test]
async fn attempts_still_in_flight_count_against_the_code(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    request_code(&app, &user.email).await?;
    let code = last_code(&mail);

    cache::increment_or_add(&attempts_key(&user.email), MAX_ATTEMPTS, MINUTES.minutes()).await?;

    sign_in(&app, &user.email, &code)
        .await?
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn every_address_gets_the_same_work_queued(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let queue = queue::fake();

    request_code(&app, &user.email)
        .await?
        .assert_redirect_back_without_errors();
    request_code(&app, "nobody@example.com")
        .await?
        .assert_redirect_back_without_errors();

    queue.assert_pushed_times::<SendLoginCode>(2);
    for email in [user.email.as_str(), "nobody@example.com"] {
        queue.assert_pushed_where::<SendLoginCode>(|job| job.email == email && job.locale == Locale::En);
    }

    Ok(())
}

#[laravel::test]
async fn admin_b07_the_code_email_names_the_workspace_as_administration_saved_it(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    app::actions::settings::write(None, "workspace.name", &json!("Board office")).await?;
    app.post(route!(login_codes::store)?)
        .from(&route!(login_codes::create)?)
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect_back_without_errors();

    mail.assert_queued_where::<LoginCode>(|queued| queued.subject().contains("Board office"));

    Ok(())
}

#[laravel::test]
async fn the_code_email_is_in_the_readers_language(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    app.post(route!(login_codes::store)?)
        .from(&route!(login_codes::create)?)
        .header("accept-language", "ar")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect_back_without_errors();

    mail.assert_queued_where::<LoginCode>(|queued| {
        queued.subject().starts_with("رمز دخولك") && queued.html().is_some_and(|html| html.contains(r#"dir="rtl""#))
    });

    Ok(())
}

#[laravel::test]
async fn signing_in_with_a_code_returns_to_the_page_asked_for(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    let wanted = route!(home::show, tab = "tasks")?;

    let guest = app.get(wanted.clone()).await;
    guest.assert_redirect_to(route!(sessions::create)?);

    request_code(&app, &user.email).await?;
    let code = last_code(&mail);

    app.post(route!(code_logins::store)?)
        .from(&route!(login_codes::create)?)
        .form([("email", user.email.as_str()), ("code", code.as_str())])
        .with_cookies_from(&guest)
        .await
        .assert_redirect_to(wanted)
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn admin_b64_no_code_is_sent_while_the_method_is_off(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    app::actions::settings::write(None, "auth.sign_in_methods", &serde_json::json!(["password"])).await?;

    app.get(route!(login_codes::create)?).await.assert_not_found();
    request_code(&app, &user.email).await?.assert_not_found();

    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn admin_b64_a_code_sent_before_the_method_went_off_signs_nobody_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    request_code(&app, &user.email).await?;
    app::actions::settings::write(None, "auth.sign_in_methods", &serde_json::json!(["password"])).await?;

    sign_in(&app, &user.email, &last_code(&mail))
        .await?
        .assert_not_found()
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn admin_b03_a_deactivated_member_is_sent_no_code(app: Application) -> laravel::Result<()> {
    let user = User::factory().inactive().create().await?;
    let mail = mail::fake();

    request_code(&app, &user.email)
        .await?
        .assert_redirect_back_without_errors();

    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn admin_b63_the_action_itself_limits_the_codes_sent(app: Application) -> laravel::Result<()> {
    let queue = queue::fake();
    let mut sent = 0;

    for _ in 0..3 {
        for _ in 0..3 {
            sent += usize::from(request("a@example.com", Locale::En).await?);
        }
        assert!(!request("a@example.com", Locale::En).await?);
        app.travel((MINUTES + 1).minutes());
    }
    assert_eq!(sent, 9);
    assert!(request("a@example.com", Locale::En).await?);
    assert!(!request("a@example.com", Locale::En).await?);
    queue.assert_pushed_times::<SendLoginCode>(10);

    Ok(())
}
