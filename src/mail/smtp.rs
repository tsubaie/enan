use std::fmt;
use std::time::Duration;

use laravel::mail::{Email, SentMessage, Transport};
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::actions::{mail_settings, settings};

/// ADMIN-B61: why a message was not sent, in words an administrator can act on: `auth`, `network`,
/// `tls`, `rejected`, `credentials` (the saved password can no longer be read), `server`, or
/// `not_configured`.
#[derive(Debug)]
pub struct MailFailure(pub &'static str);

impl fmt::Display for MailFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "mail was not sent: {}", self.0)
    }
}

impl std::error::Error for MailFailure {}

/// ADMIN-B60: sends through the server saved in Administration, else the server's `SMTP_*`
/// settings, read at each send so a change takes effect without a restart.
pub struct SmtpTransport;

impl Transport for SmtpTransport {
    async fn send(&self, email: &Email) -> laravel::Result<SentMessage> {
        let Some(server) = mail_settings::server().await? else {
            return Err(MailFailure("not_configured").into());
        };
        let workspace = settings::text("workspace.name").await?;
        let rejected = |_| laravel::Error::from(MailFailure("rejected"));

        // ADMIN-B62: the sender's name is the workspace's.
        let from = Mailbox::new(Some(workspace), server.from_address.parse().map_err(rejected)?);
        let mut message = Message::builder().from(from).subject(email.subject());

        for to in email.to() {
            message = message.to(Mailbox::new(
                to.name().map(str::to_owned),
                to.email().parse().map_err(rejected)?,
            ));
        }

        let text = email.text().unwrap_or_default().to_owned();
        let message = match email.html() {
            Some(html) => message.multipart(MultiPart::alternative_plain_html(text, html.to_owned())),
            None => message.body(text),
        }
        .map_err(|_| MailFailure("rejected"))?;

        // ADMIN-B61: port 465 is TLS from the first byte; any other port must upgrade with STARTTLS.
        let relay = if server.port == 465 {
            AsyncSmtpTransport::<Tokio1Executor>::relay(&server.host)
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&server.host)
        }
        .map_err(|_| MailFailure("tls"))?
        .port(u16::try_from(server.port).unwrap_or(587))
        .timeout(Some(Duration::from_secs(20)));

        let relay = match server.password {
            Some(password) if !server.username.is_empty() => {
                relay.credentials(Credentials::new(server.username, password))
            }
            _ => relay,
        };

        relay.build().send(message).await.map_err(|error| {
            let reason = failure(&error);
            tracing::warn!(reason, "Mail was not sent");

            MailFailure(reason)
        })?;

        Ok(SentMessage::new(email.id()))
    }
}

fn failure(error: &lettre::transport::smtp::Error) -> &'static str {
    let code = error.status().map(|code| code.to_string());

    if error.is_tls() {
        "tls"
    } else if matches!(code.as_deref(), Some("530" | "534" | "535")) {
        "auth"
    } else if code.is_some() {
        "rejected"
    } else if error.is_timeout() || !error.is_response() {
        "network"
    } else {
        "server"
    }
}
