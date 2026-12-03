use app::actions::login_codes::{MAX_ATTEMPTS, MINUTES, attempts_key, code_key};
use app::jobs::SendLoginCode;
use app::mail::LoginCode;
use app::models::User;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::{cache, mail, queue};

async fn request_code(app: &Application, email: &str) -> TestResponse {
    app.post("/login/code").from("/login").form([("email", email)]).await
}

async fn sign_in(app: &Application, email: &str, code: &str) -> TestResponse {
    app.post("/login/code/sign-in")
        .from("/login")
        .form([("email", email), ("code", code)])
        .await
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
        .await
        .assert_redirect_back_without_errors();

    let code = last_code(&mail);
    assert_eq!(code.len(), 6);
    assert!(code.chars().all(|c| c.is_ascii_digit()));
    mail.assert_queued_where::<LoginCode>(|queued| {
        queued.has_to(&user.email) && queued.html().is_some_and(|html| html.contains(&code))
    });

    sign_in(&app, &user.email, &code)
        .await
        .assert_redirect_to("/")
        .assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn an_unknown_address_gets_the_same_answer_and_no_email(app: Application) {
    let mail = mail::fake();

    request_code(&app, "nobody@example.com")
        .await
        .assert_redirect_back_without_errors();

    mail.assert_nothing_sent();
}

#[laravel::test]
async fn the_code_is_stored_only_as_a_hash(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    request_code(&app, &user.email).await;

    let stored: String = cache::get(&code_key(&user.email)).await?.expect("a stored code");
    assert!(stored.starts_with("$2"));
    assert_ne!(stored, last_code(&mail));

    Ok(())
}

#[laravel::test]
async fn a_code_works_only_once(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    request_code(&app, &user.email).await;
    let code = last_code(&mail);

    sign_in(&app, &user.email, &code).await.assert_authenticated_as(&user);

    sign_in(&app, &user.email, &code)
        .await
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_code_expires_after_ten_minutes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    request_code(&app, &user.email).await;
    let code = last_code(&mail);

    app.travel(11.minutes());

    sign_in(&app, &user.email, &code)
        .await
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn five_wrong_guesses_discard_the_code(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    request_code(&app, &user.email).await;
    let code = last_code(&mail);
    let wrong = if code == "000000" { "111111" } else { "000000" };

    for _ in 0..5 {
        sign_in(&app, &user.email, wrong)
            .await
            .assert_redirect_back_with_errors(&["code"]);
    }

    sign_in(&app, &user.email, &code)
        .await
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_new_code_replaces_the_old_one(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    request_code(&app, &user.email).await;
    let first = last_code(&mail);
    request_code(&app, &user.email).await;
    let second = last_code(&mail);

    if first != second {
        sign_in(&app, &user.email, &first)
            .await
            .assert_redirect_back_with_errors(&["code"]);
    }

    sign_in(&app, &user.email, &second).await.assert_authenticated_as(&user);

    Ok(())
}

#[laravel::test]
async fn sending_codes_to_one_address_is_throttled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    for _ in 0..3 {
        request_code(&app, &user.email).await.assert_redirect();
    }

    request_code(&app, &user.email)
        .await
        .assert_redirect_back_with_errors(&["email"]);
    mail.assert_queued_times::<LoginCode>(3);

    app.travel(11.minutes());

    request_code(&app, &user.email).await.assert_redirect();

    Ok(())
}

#[laravel::test]
async fn guessing_from_one_address_is_throttled(app: Application) {
    for _ in 0..10 {
        sign_in(&app, "someone@example.com", "000000").await;
    }

    sign_in(&app, "someone@example.com", "000000").await.assert_status(429);
}

#[laravel::test]
async fn attempts_still_in_flight_count_against_the_code(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    request_code(&app, &user.email).await;
    let code = last_code(&mail);

    cache::increment_or_add(&attempts_key(&user.email), MAX_ATTEMPTS, MINUTES.minutes()).await?;

    sign_in(&app, &user.email, &code)
        .await
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn every_address_gets_the_same_work_queued(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let queue = queue::fake();

    request_code(&app, &user.email)
        .await
        .assert_redirect_back_without_errors();
    request_code(&app, "nobody@example.com")
        .await
        .assert_redirect_back_without_errors();

    queue.assert_pushed_times::<SendLoginCode>(2);

    Ok(())
}

#[laravel::test]
async fn the_code_email_is_in_the_readers_language(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    app.post("/login/code")
        .from("/login")
        .header("accept-language", "ar")
        .form([("email", user.email.as_str())])
        .await
        .assert_redirect_back_without_errors();

    mail.assert_queued_where::<LoginCode>(|queued| {
        queued.subject().starts_with("رمز دخولك") && queued.html().is_some_and(|html| html.contains(r#"dir="rtl""#))
    });

    Ok(())
}
