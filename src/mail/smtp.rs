use std::fmt;
use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;

use laravel::mail::{Email, SentMessage, Transport};
use laravel::task;
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::actions::{mail_settings, settings};
use crate::config::services::MailServer;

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

        let port = u16::try_from(server.port).unwrap_or(587);

        ensure_public_host(&server.host, port).await?;

        // ADMIN-B61: port 465 is TLS from the first byte; any other port must upgrade with STARTTLS.
        let relay = if server.port == 465 {
            AsyncSmtpTransport::<Tokio1Executor>::relay(&server.host)
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&server.host)
        }
        .map_err(|_| MailFailure("tls"))?
        .port(port)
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

/// Rejects loopback, private, link-local, and bare internal hostnames unless `SMTP_ALLOW_PRIVATE=true`.
pub fn is_blocked_host(host: &str) -> bool {
    if laravel::config().section::<MailServer>().allow_private {
        return false;
    }

    let host = host.trim_end_matches('.');

    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || !host.contains('.')
    {
        return true;
    }

    host.parse::<IpAddr>().is_ok_and(is_non_public_ip)
}

async fn ensure_public_host(host: &str, port: u16) -> laravel::Result<()> {
    if laravel::config().section::<MailServer>().allow_private {
        return Ok(());
    }
    if is_blocked_host(host) {
        return Err(MailFailure("network").into());
    }

    let target = (host.to_owned(), port);
    let addresses = task::spawn_blocking(move || target.to_socket_addrs().map(|iter| iter.collect::<Vec<_>>()))
        .await
        .map_err(|_| MailFailure("network"))?
        .map_err(|_| MailFailure("network"))?;

    if addresses.is_empty() || addresses.iter().any(|address| is_non_public_ip(address.ip())) {
        return Err(MailFailure("network").into());
    }

    Ok(())
}

fn is_non_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                || matches!(v4.octets(), [100, 64..=127, _, _] | [0, _, _, _])
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_non_public_ip(IpAddr::V4(mapped));
            }
            let first = v6.segments()[0];
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}
