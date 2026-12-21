use laravel::http::{Response, StatusCode, header};
use laravel::prelude::*;
use serde_json::json;

use crate::config::mcp::Mcp;

/// RFC 9728 protected resource metadata, served at both `/.well-known/oauth-protected-resource/mcp`
/// and root fallback `/.well-known/oauth-protected-resource`.
pub async fn protected_resource() -> Response {
    let Ok(cfg) = Mcp::current().validated() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let body = json!({
        "resource": cfg.resource,
        "authorization_servers": [cfg.origin],
        "bearer_methods_supported": ["header"],
        "scopes_supported": cfg.enabled_resource_scopes,
    });

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}

/// RFC 8414 authorization server metadata, served at `/.well-known/oauth-authorization-server`.
pub async fn authorization_server() -> Response {
    let Ok(cfg) = Mcp::current().validated() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let body = json!({
        "issuer": cfg.origin,
        "authorization_endpoint": cfg.authorization_endpoint,
        "token_endpoint": cfg.token_endpoint,
        "registration_endpoint": cfg.registration_endpoint,
        "revocation_endpoint": cfg.revocation_endpoint,
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "scopes_supported": cfg.enabled_authz_scopes,
    });

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body.to_string(),
    )
        .into_response()
}
