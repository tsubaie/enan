use app::actions::login_codes::code_key;
use app::jobs::SendLoginCode;
use app::mail::LoginCode;
use app::models::User;
use app::support::locale::Locale;
use laravel::testing::prelude::*;
use laravel::{cache, mail};

#[laravel::test]
async fn the_job_emails_a_code_to_the_account(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    app.job(SendLoginCode {
        email: user.email.clone(),
        locale: Locale::Ar,
    })
    .await
    .assert_succeeded();

    mail.assert_queued_where::<LoginCode>(|queued| {
        queued.has_to(&user.email) && queued.mailable().locale == Locale::Ar
    });
    assert!(cache::get::<String>(&code_key(&user.email)).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn the_job_does_nothing_for_an_address_without_an_account(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    app.job(SendLoginCode {
        email: "nobody@example.com".to_owned(),
        locale: Locale::En,
    })
    .await
    .assert_succeeded();

    mail.assert_nothing_sent();
    assert!(cache::get::<String>(&code_key("nobody@example.com")).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn running_the_job_again_replaces_the_code(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();
    let job = || SendLoginCode {
        email: user.email.clone(),
        locale: Locale::En,
    };

    app.job(job()).await.assert_succeeded();
    let first = cache::get::<String>(&code_key(&user.email)).await?;

    app.job(job()).await.assert_succeeded();
    let second = cache::get::<String>(&code_key(&user.email)).await?;

    mail.assert_queued_times::<LoginCode>(2);
    assert!(second.is_some());
    assert_ne!(first, second);

    Ok(())
}
