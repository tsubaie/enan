use laravel::config::mail::{Mail, MailerConfig};
use laravel::config::{self, Env};

/// The mailer that sends through the server saved in Administration (ADMIN-B60).
pub const WORKSPACE_MAILER: &str = "workspace";

#[config::section]
fn mail(env: &Env) -> Mail {
    let mut mail = Mail::from_env(env);

    mail.add_mailer(WORKSPACE_MAILER, MailerConfig::custom(WORKSPACE_MAILER));

    // With no MAIL_MAILER the workspace's own server sends, so mail set up on the page works at once.
    if env.get::<String>("MAIL_MAILER").is_none() {
        mail.default = WORKSPACE_MAILER.to_owned();
    }

    mail
}
