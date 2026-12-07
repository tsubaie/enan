use app::actions::mail_settings;
use app::http::handlers::{mail_settings as handler, mail_tests, sessions};
use app::mail::TestMessage;
use app::models::{AuditEntry, MailSettings, User};
use laravel::mail;
use laravel::testing::prelude::*;

const SERVER: [(&str, &str); 5] = [
    ("host", "SMTP.Example.com"),
    ("port", "465"),
    ("username", "mailer"),
    ("password", "a-mail-password"),
    ("from_address", "office@example.com"),
];

#[laravel::test]
async fn admin_b60_mail_settings_are_an_administrators(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;

    app.get(route!(handler::show)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.get(route!(handler::show)?)
        .acting_as(&member)
        .await
        .assert_status(403);
    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&member)
        .form(SERVER)
        .await
        .assert_status(403);
    app.delete(route!(handler::destroy)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);
    app.post(route!(mail_tests::store)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);

    assert_eq!(MailSettings::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn admin_b60_a_saved_server_is_sealed_and_never_sent_to_the_page(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form(SERVER)
        .await
        .assert_redirect_back_without_errors();

    // The column holds ciphertext, not the password.
    let stored: String = laravel::db::query!("SELECT password FROM mail_settings")
        .scalar()
        .await?
        .expect("a stored password");
    assert!(!stored.contains("a-mail-password"));

    let server = mail_settings::server().await?.expect("the server");
    assert_eq!(server.host, "smtp.example.com");
    assert_eq!(server.password.as_deref(), Some("a-mail-password"));

    app.get(route!(handler::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("a-mail-password")
        .assert_inertia()
        .component("admin/Mail")
        .equals("mail.source", "saved")
        .equals("mail.port", 465)
        .equals("mail.has_password", true)
        .missing("mail.password");

    let entry = AuditEntry::first_where(AuditEntry::action.eq("mail_settings.saved"))
        .await?
        .expect("the entry");
    assert!(
        !entry
            .details
            .unwrap_or_default()
            .to_string()
            .contains("a-mail-password")
    );

    Ok(())
}

#[laravel::test]
async fn admin_b60_an_empty_password_keeps_the_saved_one_and_removal_clears_all(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form(SERVER)
        .await;
    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("host", "smtp.example.com"),
            ("port", "587"),
            ("username", "mailer"),
            ("from_address", "office@example.com"),
        ])
        .await
        .assert_redirect_back_without_errors();

    let server = mail_settings::server().await?.expect("the server");
    assert_eq!(
        (server.port, server.password.as_deref()),
        (587, Some("a-mail-password"))
    );

    app.delete(route!(handler::destroy)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();
    assert_eq!(mail_settings::status().await?.source, "none");

    Ok(())
}

#[laravel::test]
async fn admin_b60_a_host_with_a_scheme_or_a_bad_port_is_refused(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("host", "https://smtp.example.com/x"),
            ("port", "70000"),
            ("from_address", "nobody"),
        ])
        .await
        .assert_redirect_back_with_errors(&["host", "port", "from_address"]);

    assert_eq!(MailSettings::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn admin_b61_the_test_message_goes_to_the_administrator_who_asked(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    // With no server nothing is attempted.
    let mail = mail::fake();
    app.post(route!(mail_tests::store)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_with_errors(&["mail"]);
    mail.assert_nothing_sent();

    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form(SERVER)
        .await;
    app.post(route!(mail_tests::store)?)
        .from("/")
        .acting_as(&admin)
        .header("accept-language", "ar")
        .await
        .assert_redirect_back_without_errors();

    mail.assert_sent_where::<TestMessage>(|sent| sent.has_to(&admin.email));

    Ok(())
}

#[laravel::test]
async fn admin_b60_a_saved_password_is_not_kept_for_another_host(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form(SERVER)
        .await;
    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("host", "smtp.elsewhere.example"),
            ("port", "465"),
            ("username", "mailer"),
            ("from_address", "office@example.com"),
        ])
        .await
        .assert_redirect_back_without_errors();

    let server = mail_settings::server().await?.expect("the server");
    assert_eq!(
        (server.host.as_str(), server.password),
        ("smtp.elsewhere.example", None)
    );

    Ok(())
}

// No mail fake here, and the tests' MAIL_MAILER is `log`: the test message still goes to the
// workspace's own transport, which stops before any connection because the saved password cannot be read.
#[laravel::test]
async fn admin_b61_a_password_that_can_no_longer_be_read_is_named_and_can_be_replaced(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form(SERVER)
        .await;
    // What a password sealed with another application key looks like to this server.
    laravel::db::query!("UPDATE mail_settings SET password = 'not-sealed-with-this-key'")
        .update()
        .await?;

    app.get(route!(handler::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("mail.source", "saved")
        .equals("mail.has_password", false);
    app.post(route!(mail_tests::store)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_invalid_messages(&[("mail", "credentials")]);

    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form(SERVER)
        .await
        .assert_redirect_back_without_errors();
    let server = mail_settings::server().await?.expect("the server");
    assert_eq!(server.password.as_deref(), Some("a-mail-password"));

    Ok(())
}

fn with_a_server_from_the_environment() -> Application {
    app::testing::configure()
        .with_envs([
            ("SMTP_HOST", "SMTP.Server.example"),
            ("SMTP_PORT", "2525"),
            ("SMTP_USER", "relay"),
            ("SMTP_PASSWORD", "a-server-password"),
            ("MAIL_FROM", "server@example.com"),
        ])
        .create()
}

#[laravel::test(app = with_a_server_from_the_environment)]
async fn admin_b60_the_servers_own_password_is_kept_for_its_own_host_and_user_only(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let save = async |host: &str, username: &str| -> laravel::Result<mail_settings::Server> {
        app.put(route!(handler::update)?)
            .from("/")
            .acting_as(&admin)
            .form([
                ("host", host),
                ("port", "587"),
                ("username", username),
                ("from_address", "office@example.com"),
            ])
            .await
            .assert_redirect_back_without_errors();

        Ok(mail_settings::server().await?.expect("the server"))
    };

    // Nothing saved: the server's own settings send, and the page never has the password.
    let server = mail_settings::server().await?.expect("the server");
    assert_eq!(
        (server.host.as_str(), server.port, server.password.as_deref()),
        ("SMTP.Server.example", 2525, Some("a-server-password"))
    );
    app.get(route!(handler::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("a-server-password")
        .assert_inertia()
        .equals("mail.source", "environment")
        .equals("mail.username", "relay")
        .equals("mail.has_password", true);

    // Another host, or another user, is never offered the server's password.
    assert_eq!(save("smtp.elsewhere.example", "relay").await?.password, None);
    mail_settings::remove(&admin).await?;
    assert_eq!(save("smtp.server.example", "someone-else").await?.password, None);
    mail_settings::remove(&admin).await?;

    // The same host and user, with the password left empty, keeps it.
    let kept = save("smtp.server.example", "relay").await?;
    assert_eq!(kept.password.as_deref(), Some("a-server-password"));
    assert_eq!(mail_settings::status().await?.source, "saved");

    Ok(())
}

#[laravel::test]
async fn admin_b60_private_and_internal_smtp_hosts_are_refused(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    for host in ["localhost", "127.0.0.1", "10.0.0.1", "169.254.169.254", "postgres"] {
        app.put(route!(handler::update)?)
            .from("/")
            .acting_as(&admin)
            .form([("host", host), ("port", "587"), ("from_address", "office@example.com")])
            .await
            .assert_redirect_back_with_errors(&["host"]);
    }

    assert_eq!(MailSettings::query().count().await?, 0);

    Ok(())
}

fn with_private_smtp_allowed() -> Application {
    app::testing::configure()
        .with_env("SMTP_ALLOW_PRIVATE", "true")
        .create()
}

#[laravel::test(app = with_private_smtp_allowed)]
async fn admin_b60_private_smtp_host_is_allowed_when_opted_in(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("host", "127.0.0.1"),
            ("port", "1025"),
            ("from_address", "office@example.com"),
        ])
        .await
        .assert_redirect_back_without_errors();

    assert_eq!(MailSettings::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn admin_b61_test_email_endpoint_is_throttled(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let _mail = mail::fake();

    app.put(route!(handler::update)?)
        .from("/")
        .acting_as(&admin)
        .form(SERVER)
        .await;

    for _ in 0..5 {
        app.post(route!(mail_tests::store)?)
            .from("/")
            .acting_as(&admin)
            .await
            .assert_redirect_back_without_errors();
    }

    app.post(route!(mail_tests::store)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_status(429);

    Ok(())
}

fn with_loopback_env_smtp() -> Application {
    app::testing::configure()
        .with_envs([
            ("SMTP_HOST", "127.0.0.1"),
            ("SMTP_PORT", "2525"),
            ("MAIL_FROM", "office@example.com"),
        ])
        .create()
}

#[laravel::test(app = with_loopback_env_smtp)]
async fn admin_b61_smtp_transport_refuses_env_configured_private_host(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    // Without mail::fake(), the real SmtpTransport runs and rejects the loopback host as "network".
    let outcome = mail_settings::send_test(&admin, app::support::locale::Locale::En).await?;
    assert_eq!(outcome, Err("network"));
    let _ = app;

    Ok(())
}
