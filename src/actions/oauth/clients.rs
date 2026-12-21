use laravel::db::Json;
use laravel::model::create;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};

use crate::actions::oauth::{OAuthError, generate_secret};
use crate::config::mcp::{Mcp, ValidatedMcpConfig, parse_loopback_redirect_uri};
use crate::models::{OAuthClient, OAuthClientType};

const MAX_REDIRECT_URIS: usize = 10;
const MAX_CLIENT_NAME_CHARS: usize = 120;

#[derive(Debug, Deserialize)]
pub struct ClientRegistrationInput {
    pub redirect_uris: Option<Vec<String>>,
    pub client_name: Option<String>,
    pub grant_types: Option<Vec<String>>,
    pub response_types: Option<Vec<String>>,
    pub token_endpoint_auth_method: Option<String>,
    pub scope: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct RegisteredClient {
    pub client_id: String,
    pub client_id_issued_at: i64,
    pub client_name: String,
    pub redirect_uris: Vec<String>,
    pub grant_types: Vec<String>,
    pub response_types: Vec<String>,
    pub token_endpoint_auth_method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

/// RFC 7591 public-client dynamic registration. Registration grants zero access by itself.
pub async fn register(
    cfg: &ValidatedMcpConfig,
    input: ClientRegistrationInput,
) -> laravel::Result<Result<RegisteredClient, OAuthError>> {
    let Some(raw_redirects) = input.redirect_uris else {
        return Ok(Err(OAuthError::invalid_redirect_uri("redirect_uris is required.")));
    };
    if raw_redirects.is_empty() || raw_redirects.len() > MAX_REDIRECT_URIS {
        return Ok(Err(OAuthError::invalid_redirect_uri(
            "redirect_uris must contain between 1 and 10 URIs.",
        )));
    }

    let mut hosted_count = 0usize;
    let mut native_count = 0usize;
    let mut redirect_uris = Vec::with_capacity(raw_redirects.len());

    for raw in raw_redirects {
        let uri = raw.trim().to_owned();
        if uri.is_empty() || uri.len() > 2048 {
            return Ok(Err(OAuthError::invalid_redirect_uri("Invalid redirect URI.")));
        }

        if cfg.hosted_redirect_uris.contains(&uri) {
            hosted_count += 1;
        } else if cfg.allow_loopback_redirects && parse_loopback_redirect_uri(&uri, false).is_some() {
            native_count += 1;
        } else {
            return Ok(Err(OAuthError::invalid_redirect_uri(
                "Redirect URI is not allowed for this workspace.",
            )));
        }

        if !redirect_uris.contains(&uri) {
            redirect_uris.push(uri);
        }
    }

    // Separate hosted and native registrations so a native loopback client can never inherit hosted redirects.
    if hosted_count > 0 && native_count > 0 {
        return Ok(Err(OAuthError::invalid_redirect_uri(
            "Cannot mix hosted and native loopback redirect URIs in one client registration.",
        )));
    }
    let client_type = if native_count > 0 {
        OAuthClientType::Native
    } else {
        OAuthClientType::Hosted
    };

    let auth_method = input
        .token_endpoint_auth_method
        .as_deref()
        .map(str::trim)
        .unwrap_or("none");
    if auth_method != "none" {
        return Ok(Err(OAuthError::invalid_client_metadata(
            "Only public clients with token_endpoint_auth_method=none are supported.",
        )));
    }

    let grant_types = match input.grant_types {
        Some(types) if !types.is_empty() => {
            for grant_type in &types {
                if !matches!(grant_type.as_str(), "authorization_code" | "refresh_token") {
                    return Ok(Err(OAuthError::invalid_client_metadata(
                        "Unsupported grant_type; allowed values are authorization_code and refresh_token.",
                    )));
                }
            }
            if !types.iter().any(|g| g == "authorization_code") {
                return Ok(Err(OAuthError::invalid_client_metadata(
                    "grant_types must include authorization_code.",
                )));
            }
            types
        }
        Some(_) => {
            return Ok(Err(OAuthError::invalid_client_metadata(
                "grant_types must not be empty.",
            )));
        }
        None => vec!["authorization_code".to_owned(), "refresh_token".to_owned()],
    };

    let response_types = match input.response_types {
        Some(types) if !types.is_empty() => {
            if types.iter().any(|t| t != "code") {
                return Ok(Err(OAuthError::invalid_client_metadata(
                    "Only response_type=code is supported.",
                )));
            }
            vec!["code".to_owned()]
        }
        Some(_) => {
            return Ok(Err(OAuthError::invalid_client_metadata(
                "response_types must not be empty.",
            )));
        }
        None => vec!["code".to_owned()],
    };

    let requested_scope = input
        .scope
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(500).collect::<String>());

    let client_name = normalize_client_name(input.client_name.as_deref());

    let mcp_cfg = Mcp::current();
    let active_count = OAuthClient::query()
        .filter(OAuthClient::disabled_at.is_null())
        .count()
        .await?;

    if active_count >= mcp_cfg.dcr_max_clients {
        let cutoff = laravel::now().timestamp() - (mcp_cfg.dcr_unused_ttl_days as i64 * 24).hours();
        OAuthClient::query()
            .filter(OAuthClient::last_used_at.is_null() & OAuthClient::created_at.lt(cutoff))
            .delete()
            .await?;

        let remaining = OAuthClient::query()
            .filter(OAuthClient::disabled_at.is_null())
            .count()
            .await?;
        if remaining >= mcp_cfg.dcr_max_clients {
            return Ok(Err(OAuthError::invalid_client_metadata(
                "Client registration capacity reached.",
            )));
        }
    }

    let opaque_client_id = generate_secret("enan_cid_")?;
    let client = create!(OAuthClient {
        client_id: opaque_client_id.as_str(),
        client_name: client_name.as_str(),
        client_type: client_type,
        redirect_uris: Json(redirect_uris.clone()),
        grant_types: Json(grant_types.clone()),
        response_types: Json(response_types.clone()),
        token_endpoint_auth_method: "none",
        requested_scope: requested_scope.clone(),
    })
    .await?;

    Ok(Ok(RegisteredClient {
        client_id: client.client_id,
        client_id_issued_at: client.created_at.as_second(),
        client_name: client.client_name,
        redirect_uris,
        grant_types,
        response_types,
        token_endpoint_auth_method: client.token_endpoint_auth_method,
        scope: client.requested_scope,
    }))
}

pub async fn find_active(client_id: &str) -> laravel::Result<Option<OAuthClient>> {
    OAuthClient::first_where(OAuthClient::client_id.eq(client_id) & OAuthClient::disabled_at.is_null()).await
}

fn normalize_client_name(raw: Option<&str>) -> String {
    let cleaned: String = raw
        .unwrap_or("")
        .chars()
        .filter(|ch| !ch.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let trimmed: String = cleaned.chars().take(MAX_CLIENT_NAME_CHARS).collect();
    if trimmed.is_empty() {
        "MCP Client".to_owned()
    } else {
        trimmed
    }
}
