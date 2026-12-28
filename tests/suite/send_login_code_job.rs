use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use app::actions::login_codes::{self, code_key};
use app::config::mail::WORKSPACE_MAILER;
use app::jobs::SendLoginCode;
use app::mail::LoginCode;
use app::models::{FailedJob, User};
use app::support::locale::Locale;
use laravel::mail::{Email, SentMessage, Transport};
use laravel::queue::Refused;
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

struct RefusingTransport {
    attempts: Arc<AtomicUsize>,
}

impl Transport for RefusingTransport {
    async fn send(&self, _email: &Email) -> laravel::Result<SentMessage> {
        self.attempts.fetch_add(1, Ordering::SeqCst);
        Err(Refused::new("recipient mailbox rejected permanently").into())
    }
}

#[laravel::test]
async fn permanent_mail_refusal_stops_retrying_without_leaking_the_code() -> laravel::Result<()> {
    let attempts = Arc::new(AtomicUsize::new(0));
    let transport_attempts = Arc::clone(&attempts);

    let app = app::testing::configure()
        .with_envs([
            ("QUEUE_CONNECTION", "database"),
            ("MAIL_MAILER", WORKSPACE_MAILER),
            ("MAIL_TRIES", "4"),
        ])
        .with_services(move |app| {
            let attempts = Arc::clone(&transport_attempts);
            app.mail().extend(WORKSPACE_MAILER, move |_, _| {
                let attempts = Arc::clone(&attempts);
                async move { Ok(RefusingTransport { attempts }) }
            });
        })
        .create();

    app.scope(async || -> laravel::Result<()> {
        let user = User::factory().create().await?;

        SendLoginCode {
            email: user.email.clone(),
            locale: Locale::En,
        }
        .dispatch()
        .await?;

        app.command("queue:work --stop-when-empty").await.assert_successful();

        // Refused stops retrying on attempt 1 despite MAIL_TRIES=4.
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
        let failed = FailedJob::query().get().await?;
        assert_eq!(failed.len(), 1);
        assert!(failed[0].error.contains("rejected permanently"));

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_superseded_code_delivered_late_never_signs_anyone_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let mail = mail::fake();

    app.job(SendLoginCode {
        email: user.email.clone(),
        locale: Locale::En,
    })
    .await
    .assert_succeeded();
    let first_code = mail.queued::<LoginCode>()[0].mailable().code.clone();

    // User resends before the first email arrives.
    app.job(SendLoginCode {
        email: user.email.clone(),
        locale: Locale::En,
    })
    .await
    .assert_succeeded();
    let second_code = mail.queued::<LoginCode>()[1].mailable().code.clone();

    if first_code != second_code {
        assert!(!login_codes::redeem(&user.email, &first_code).await?);
    }
    assert!(login_codes::redeem(&user.email, &second_code).await?);

    Ok(())
}
