use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::{audit, mail_settings, settings};
use crate::config::mail::WORKSPACE_MAILER;
use crate::models::User;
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
        // A code needs mail: the workspace's own server, or a mailer the server was given (MAIL_MAILER).
        (
            "code",
            mail_settings::status().await?.source != "none" || laravel::config().mail.default != WORKSPACE_MAILER,
        ),
        ("google", google_client_id().is_some()),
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

/// ADMIN-B65: the Google client the server was given, which is where the framework reads it from.
pub fn google_client_id() -> Option<String> {
    laravel::config()
        .social
        .client("google")
        .map(|client| client.client_id.clone())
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
        crate::models::AuditEntry::WORKSPACE,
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
