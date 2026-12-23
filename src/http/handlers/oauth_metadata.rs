use laravel::prelude::*;
use serde_json::{Value, json};

use crate::actions::oauth;
use crate::config::mcp;

/// MCP-B03: where Claude learns who signs its members in (RFC 9728).
pub async fn index() -> laravel::Result<Json<Value>> {
    let mut scopes = oauth::offered().await?;
    scopes.retain(|scope| *scope != oauth::OFFLINE);

    Ok(Json(json!({
        "resource": mcp::resource(),
        "authorization_servers": [mcp::address("")],
        "bearer_methods_supported": ["header"],
        "scopes_supported": scopes,
    })))
}

/// MCP-B03: how it signs them in (RFC 8414).
pub async fn show() -> laravel::Result<Json<Value>> {
    Ok(Json(json!({
        "issuer": mcp::address(""),
        "authorization_endpoint": mcp::address("/oauth/authorize"),
        "token_endpoint": mcp::address("/oauth/token"),
        "registration_endpoint": mcp::address("/oauth/register"),
        "revocation_endpoint": mcp::address("/oauth/revoke"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "scopes_supported": oauth::offered().await?,
    })))
}
