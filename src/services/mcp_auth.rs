use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::http::{Response, StatusCode, header};
use laravel::prelude::*;

use crate::actions::{oauth, setup};
use crate::config::mcp::{Mcp, ValidatedMcpConfig};
use crate::models::User;

/// Stateless bearer token guard for `/mcp`. Never falls back to session cookies or query parameters.
#[singleton]
pub struct McpBearer;

impl RequestGuard for McpBearer {
    type User = User;

    async fn user(&self, request: &mut Request) -> laravel::Result<Option<User>> {
        let Ok(cfg) = Mcp::current().validated() else {
            return Err(laravel::abort(404));
        };

        if !setup::is_complete().await? {
            return Err(laravel::abort(503));
        }

        let Some(token) = request.bearer_token() else {
            return Err(unauthorized_error(&cfg, None));
        };

        let Some((user, principal)) = oauth::verify_bearer_token(&cfg, token).await? else {
            return Err(unauthorized_error(&cfg, Some("invalid_token")));
        };

        request.extensions_mut().insert(principal);
        request.extensions_mut().insert(cfg);

        Ok(Some(user))
    }
}

pub fn bearer_challenge_header(cfg: &ValidatedMcpConfig, error: Option<&str>, scope_override: Option<&str>) -> String {
    let mut parts = vec![format!("resource_metadata=\"{}\"", cfg.resource_metadata_url)];

    if let Some(err) = error {
        parts.push(format!("error=\"{err}\""));
    }

    if let Some(scope) = scope_override {
        if !scope.is_empty() {
            parts.push(format!("scope=\"{scope}\""));
        }
    } else if error.is_none() && !cfg.challenge_scopes.is_empty() {
        parts.push(format!("scope=\"{}\"", cfg.challenge_scopes.join(" ")));
    }

    format!("Bearer {}", parts.join(", "))
}

pub fn unauthorized_error(cfg: &ValidatedMcpConfig, error: Option<&str>) -> laravel::Error {
    laravel::abort(401)
        .with_header("WWW-Authenticate", bearer_challenge_header(cfg, error, None))
        .with_header("Cache-Control", "no-store")
}

pub fn insufficient_scope_response(cfg: &ValidatedMcpConfig, required_scopes: &[&str]) -> Response {
    let scope = required_scopes.join(" ");
    let header_value = bearer_challenge_header(cfg, Some("insufficient_scope"), Some(&scope));

    (
        StatusCode::FORBIDDEN,
        [
            (header::WWW_AUTHENTICATE, header_value),
            (header::CACHE_CONTROL, "no-store".to_owned()),
            (header::CONTENT_TYPE, "application/json".to_owned()),
        ],
        serde_json::json!({
            "error": "insufficient_scope",
            "error_description": "The access token does not include the required scope for this tool.",
            "scope": scope,
        })
        .to_string(),
    )
        .into_response()
}
