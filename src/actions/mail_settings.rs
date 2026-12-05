use laravel::model::{create, update};
use laravel::{db, mail};
use serde::Serialize;
use serde_json::json;

use crate::actions::{audit, settings};
use crate::config::mail::WORKSPACE_MAILER;
use crate::config::services::MailServer;
use crate::mail::{MailFailure, TestMessage};
use crate::models::{AuditEntry, MailSettings, MailSettingsPolicy, User};
use crate::support::locale::Locale;

/// ADMIN-B60: what the page shows. Never the password, saved or not: only whether there is one.
#[derive(Debug, Serialize)]
pub struct MailStatus {
    /// `saved` (set up here), `environment` (set up on the server) or `none`.
    pub source: &'static str,
    pub host: Option<String>,
    pub port: Option<i64>,
    pub username: Option<String>,
    pub from_address: Option<String>,
    pub has_password: bool,
}

pub struct Server {
    pub host: String,
    pub port: i64,
    pub username: String,
    pub password: Option<String>,
    pub from_address: String,
}

#[laravel::input]
#[validate(authorize(MailSettingsPolicy::update))]
pub struct SaveMailSettings {
    // A host name: no scheme, port or path.
    #[transform(lowercase)]
    #[validate(
        required,
        max_length(253),
        regex(r"\A[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*\z")
    )]
    pub host: String,
    #[validate(required, min_value(1), max_value(65535))]
    pub port: i64,
    #[validate(max_length(320))]
    pub username: Option<String>,
    /// Left empty, the saved password is kept.
    #[validate(max_length(1024))]
    pub password: Option<String>,
    #[validate(required, email, max_length(320))]
    pub from_address: String,
}

/// The saved server. `Some(None)` when it is there and can no longer be read: its password was
/// sealed with an application key the server no longer has.
async fn saved() -> laravel::Result<Option<Option<MailSettings>>> {
    match MailSettings::query().first().await {
        Ok(saved) => Ok(saved.map(Some)),
        Err(_) if MailSettings::query().exists().await? => Ok(Some(None)),
        Err(error) => Err(error),
    }
}

pub async fn status() -> laravel::Result<MailStatus> {
    match saved().await? {
        Some(Some(saved)) => {
            return Ok(MailStatus {
                source: "saved",
                host: Some(saved.host),
                port: Some(saved.port),
                username: Some(saved.username),
                from_address: Some(saved.from_address),
                has_password: saved.password.is_some(),
            });
        }
        // Unreadable: the page still opens, so the server can be entered again or removed.
        Some(None) => {
            return Ok(MailStatus {
                source: "saved",
                host: None,
                port: None,
                username: None,
                from_address: None,
                has_password: false,
            });
        }
        None => {}
    }

    let config = laravel::config();
    let server = config.section::<MailServer>();

    Ok(match (&server.host, &server.from) {
        (Some(host), Some(from)) => MailStatus {
            source: "environment",
            host: Some(host.clone()),
            port: Some(server.port),
            username: Some(server.user.clone().unwrap_or_default()),
            from_address: Some(from.clone()),
            has_password: server.password.is_some(),
        },
        _ => MailStatus {
            source: "none",
            host: None,
            port: None,
            username: None,
            from_address: None,
            has_password: false,
        },
    })
}

/// The server to send through, or `None` when none is set up. A saved server takes the place of the environment's.
pub async fn server() -> laravel::Result<Option<Server>> {
    if let Some(saved) = saved().await? {
        let Some(saved) = saved else {
            return Err(MailFailure("credentials").into());
        };

        return Ok(Some(Server {
            host: saved.host,
            port: saved.port,
            username: saved.username,
            password: saved.password.map(|password| password.into_inner()),
            from_address: saved.from_address,
        }));
    }

    let config = laravel::config();
    let server = config.section::<MailServer>();

    Ok(match (&server.host, &server.from) {
        (Some(host), Some(from)) => Some(Server {
            host: host.clone(),
            port: server.port,
            username: server.user.clone().unwrap_or_default(),
            password: server.password.clone(),
            from_address: from.clone(),
        }),
        _ => None,
    })
}

/// ADMIN-B60: a password left empty keeps the saved one while the host and user stay the same, so
/// a password is never offered to another server; with nothing saved yet it keeps the server's
/// `SMTP_PASSWORD` on the same condition.
pub async fn save(actor: &User, input: SaveMailSettings) -> laravel::Result<()> {
    let username = input.username.unwrap_or_default();

    db::transaction(async |_| {
        let previous = match saved().await? {
            Some(None) => {
                // What cannot be read cannot be kept: the new settings take its place.
                MailSettings::query().delete().await?;
                None
            }
            readable => readable.flatten(),
        };
        let config = laravel::config();
        let env = config.section::<MailServer>();
        let same_as_env = env.host.as_deref().map(str::to_lowercase).as_deref() == Some(input.host.as_str())
            && env.user.clone().unwrap_or_default() == username;

        let password = match (&input.password, &previous) {
            (Some(password), _) => Some(password.clone()),
            (None, Some(saved)) if saved.host == input.host && saved.username == username => {
                saved.password.clone().map(|password| password.into_inner())
            }
            (None, Some(_)) => None,
            (None, None) if same_as_env => env.password.clone(),
            (None, None) => None,
        };

        match previous {
            Some(mut saved) => {
                update!(saved {
                    host: &input.host,
                    port: input.port,
                    username: &username,
                    password: password,
                    from_address: &input.from_address,
                })
                .await?;
            }
            None => {
                create!(MailSettings {
                    host: &input.host,
                    port: input.port,
                    username: &username,
                    password: password,
                    from_address: &input.from_address,
                })
                .await?;
            }
        }

        // Audited without the password.
        audit::record_change(
            Some(actor),
            "mail_settings.saved",
            AuditEntry::WORKSPACE,
            json!({ "host": input.host, "port": input.port, "from_address": input.from_address }),
        )
        .await
    })
    .await
}

pub async fn remove(actor: &User) -> laravel::Result<()> {
    db::transaction(async |_| {
        MailSettings::query().delete().await?;

        audit::record_change(Some(actor), "mail_settings.removed", AuditEntry::WORKSPACE, json!({})).await
    })
    .await
}

/// ADMIN-B61: a test message to the administrator who asked, in their language. `Err` says in a
/// word why it was not sent; with no server set up nothing is attempted. It always goes through
/// the workspace's server, whatever `MAIL_MAILER` is, so it proves the server the page shows.
pub async fn send_test(user: &User, locale: Locale) -> laravel::Result<Result<(), &'static str>> {
    if status().await?.source == "none" {
        return Ok(Err("not_configured"));
    }

    let message = TestMessage {
        workspace: settings::text("workspace.name").await?,
        locale,
    };

    match mail::mailer(WORKSPACE_MAILER).to(&user.email).send(message).await {
        Ok(_) => Ok(Ok(())),
        Err(error) => Ok(Err(error
            .downcast_ref::<MailFailure>()
            .map_or("server", |failure| failure.0))),
    }
}
