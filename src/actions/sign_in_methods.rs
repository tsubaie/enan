use std::collections::BTreeMap;

use laravel::config::social::Credentials;
use laravel::db;
use laravel::model::{create, update};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::{audit, mail_settings, settings};
use crate::models::{AuditEntry, GoogleSettings, User};
use crate::support::settings::SIGN_IN_METHODS;

const KEY: &str = "auth.sign_in_methods";

/// ADMIN-B64: the ways in an administrator chose, which of them the server can serve, and which are
/// therefore on: exactly what the login page offers.
#[derive(Debug, Serialize)]
pub struct SignInMethods {
    pub chosen: Vec<String>,
    pub available: BTreeMap<&'static str, bool>,
    pub enabled: Vec<&'static str>,
}

pub async fn status() -> laravel::Result<SignInMethods> {
    let available = BTreeMap::from([
        ("password", true),
        // A code needs mail.
        ("code", mail_settings::can_send().await?),
        ("google", google_status().await?.client_id.is_some()),
        // shortcut: the framework has no WebAuthn, so passkeys cannot be served; port them when it does (ADMIN-B76).
        ("passkey", false),
    ]);
    let chosen: Vec<String> = serde_json::from_value(settings::get(KEY).await?).unwrap_or_default();
    let enabled: Vec<&'static str> = SIGN_IN_METHODS
        .iter()
        .copied()
        .filter(|method| chosen.iter().any(|one| one == method) && available[method])
        .collect();

    Ok(SignInMethods {
        chosen,
        available,
        // Should every chosen method stop being servable, password comes back rather than leaving no way in.
        enabled: if enabled.is_empty() { vec!["password"] } else { enabled },
    })
}

pub async fn is_enabled(method: &str) -> laravel::Result<bool> {
    Ok(status().await?.enabled.contains(&method))
}

/// A method may be switched on only while the server can serve it. One already chosen stays chosen
/// while it cannot be served, and takes effect once it can.
pub async fn can_choose(methods: &Value) -> laravel::Result<bool> {
    let now = status().await?;
    let wanted: Vec<String> = serde_json::from_value(methods.clone()).unwrap_or_default();

    Ok(wanted
        .iter()
        .all(|method| now.chosen.contains(method) || now.available.get(method.as_str()) == Some(&true)))
}

/// ADMIN-B65: what the Sign-in page shows for Google. Never the client secret, saved or not: only
/// whether there is one.
#[derive(Debug, Serialize)]
pub struct GoogleStatus {
    /// `saved` (set up here), `environment` (set up on the server) or `none`.
    pub source: &'static str,
    pub client_id: Option<String>,
    pub has_secret: bool,
}

/// The saved Google client. `Some(None)` when a row is present and can no longer be read: its
/// secret was sealed with an application key the server no longer has.
async fn saved_google() -> laravel::Result<Option<Option<GoogleSettings>>> {
    match GoogleSettings::query().first().await {
        Ok(saved) => Ok(saved.map(Some)),
        Err(_) if GoogleSettings::query().exists().await? => Ok(Some(None)),
        Err(error) => Err(error),
    }
}

/// ADMIN-B65: whether Google sign-in has a client, and from where. A saved client whose secret can
/// no longer be read reports `source = "saved"` with no client ID or secret so the page still opens
/// and the administrator can re-enter or remove it.
pub async fn google_status() -> laravel::Result<GoogleStatus> {
    match saved_google().await? {
        Some(Some(saved)) => {
            return Ok(GoogleStatus {
                source: "saved",
                client_id: Some(saved.client_id),
                has_secret: true,
            });
        }
        Some(None) => {
            return Ok(GoogleStatus {
                source: "saved",
                client_id: None,
                has_secret: false,
            });
        }
        None => {}
    }

    Ok(match laravel::config().social.client("google") {
        Some(client) => GoogleStatus {
            source: "environment",
            client_id: Some(client.client_id.clone()),
            has_secret: true,
        },
        None => GoogleStatus {
            source: "none",
            client_id: None,
            has_secret: false,
        },
    })
}

/// ADMIN-B65: the Google OAuth credentials to pass to `social::provider(Provider::GOOGLE).client(...)`.
/// A client saved in Administration takes the place of the server's `GOOGLE_CLIENT_ID`/`GOOGLE_CLIENT_SECRET`.
/// An unreadable saved client returns `None` rather than falling back silently to the environment.
pub async fn google_credentials() -> laravel::Result<Option<Credentials>> {
    if let Some(saved) = saved_google().await? {
        return Ok(saved.map(|saved| Credentials {
            client_id: saved.client_id,
            client_secret: saved.client_secret.into_inner(),
            redirect: None,
        }));
    }

    Ok(laravel::config().social.client("google").cloned())
}

/// ADMIN-B65: the Google OAuth credentials when Google is both chosen as a sign-in method and
/// configured. Returns `None` when Google is off, unconfigured, or unreadable.
pub async fn active_google_credentials() -> laravel::Result<Option<Credentials>> {
    let chosen: Vec<String> = serde_json::from_value(settings::get(KEY).await?).unwrap_or_default();
    if !chosen.iter().any(|method| method == "google") {
        return Ok(None);
    }

    google_credentials().await
}

/// ADMIN-B65: saves the workspace's Google client. A secret left empty keeps the saved one while
/// the client ID stays the same, so a secret is never paired with another client; with nothing
/// saved yet it keeps the server's `GOOGLE_CLIENT_SECRET` on the same condition. Returns `Ok(false)`
/// when no secret can be kept and none was given.
pub async fn save_google_client(
    actor: &User,
    client_id: String,
    client_secret: Option<String>,
) -> laravel::Result<bool> {
    db::transaction(async |_| {
        let existing = saved_google().await?;
        let config = laravel::config();
        let env = config.social.client("google");

        let secret = match (client_secret, &existing, env) {
            (Some(secret), _, _) => secret,
            (None, Some(Some(saved)), _) if saved.client_id == client_id => saved.client_secret.clone().into_inner(),
            (None, None, Some(client)) if client.client_id == client_id => client.client_secret.clone(),
            (None, _, _) => return Ok(false),
        };

        match existing {
            Some(Some(mut saved)) => {
                update!(saved {
                    client_id: &client_id,
                    client_secret: secret,
                })
                .await?;
            }
            Some(None) => {
                // What cannot be read cannot be kept: the new client takes its place.
                GoogleSettings::query().delete().await?;
                create!(GoogleSettings {
                    client_id: &client_id,
                    client_secret: secret,
                })
                .await?;
            }
            None => {
                create!(GoogleSettings {
                    client_id: &client_id,
                    client_secret: secret,
                })
                .await?;
            }
        }

        // Audited without the secret.
        audit::record_change(
            Some(actor),
            "google_settings.saved",
            AuditEntry::WORKSPACE,
            json!({ "client_id": client_id }),
        )
        .await?;

        Ok(true)
    })
    .await
}

pub async fn remove_google_client(actor: &User) -> laravel::Result<()> {
    db::transaction(async |_| {
        GoogleSettings::query().delete().await?;

        audit::record_change(Some(actor), "google_settings.removed", AuditEntry::WORKSPACE, json!({})).await
    })
    .await
}

/// ADMIN-B72: every sign-in is an entry naming the member and the method.
pub async fn record(user: &User, method: &str) -> laravel::Result<()> {
    audit::record_change(Some(user), "session.signed_in", user.id, json!({ "method": method })).await
}

/// ADMIN-B72: a failed attempt names the email that was tried, never a member.
pub async fn record_failure(email: &str, method: &str) -> laravel::Result<()> {
    audit::record_change(
        None,
        "session.sign_in_failed",
        AuditEntry::WORKSPACE,
        json!({ "method": method, "email": email }),
    )
    .await
}

/// ADMIN-B65: finds an existing member by their Google ID, or links them on first sign-in by their
/// verified email address. Never creates an account; returns `None` for unknown or inactive members.
pub async fn resolve_google_user(google_id: &str, verified_email: Option<&str>) -> laravel::Result<Option<User>> {
    let linked = User::first_where(User::google_id.eq(google_id)).await?;
    let user = match (linked, verified_email) {
        (Some(user), _) => Some(user),
        // The first time, the member is found by the address Google verified, and linked.
        (None, Some(email)) => match User::first_where(
            User::email.eq(email.to_lowercase()) & User::google_id.is_null() & User::is_active.eq(true),
        )
        .await?
        {
            Some(mut user) => {
                laravel::model::update!(user { google_id }).await?;

                Some(user)
            }
            None => None,
        },
        (None, None) => None,
    };

    Ok(user.filter(|user| user.is_active))
}
