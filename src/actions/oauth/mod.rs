pub mod clients;
pub mod grants;
pub mod tokens;

use std::collections::BTreeSet;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use laravel::str::Uuid;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::config::mcp::{McpDomain, ValidatedMcpConfig};
use crate::models::OAuthClientType;

pub use clients::{ClientRegistrationInput, RegisteredClient, register as register_client};
pub use grants::{
    AuthorizeParams, AuthorizeValidation, ConnectedApp, PendingAuthorization, approve_consent, get_pending,
    invalidate_after_restore, list_for_user, revoke_for_user, revoke_grant, store_pending, validate_authorize_request,
};
pub use tokens::{
    AuthCodeExchangeInput, RefreshExchangeInput, TokenResponse, exchange_authorization_code, exchange_refresh_token,
    prune_expired, revoke_token, verify_bearer_token,
};

/// Verified per-request MCP principal attached to request extensions after bearer authentication.
#[derive(Clone, Debug)]
pub struct McpPrincipal {
    pub user_id: Uuid,
    pub grant_id: Uuid,
    pub client_db_id: Uuid,
    pub client_id: String,
    pub client_name: String,
    pub client_type: OAuthClientType,
    pub resource: String,
    pub scopes: BTreeSet<String>,
    pub selected_domains: BTreeSet<McpDomain>,
}

impl McpPrincipal {
    pub fn has_scope(&self, scope: &str) -> bool {
        self.scopes.contains(scope)
    }

    pub fn has_all_scopes(&self, required: &[&str]) -> bool {
        required.iter().all(|scope| self.scopes.contains(*scope))
    }

    pub fn allows_domain(&self, cfg: &ValidatedMcpConfig, domain: McpDomain) -> bool {
        cfg.enabled_domains.contains(&domain) && self.selected_domains.contains(&domain)
    }
}

/// Standard OAuth 2.1 / RFC 7591 / RFC 8707 error response body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthError {
    pub error: &'static str,
    pub error_description: String,
    #[serde(skip)]
    pub status: u16,
}

impl OAuthError {
    pub fn invalid_request(description: impl Into<String>) -> Self {
        Self {
            error: "invalid_request",
            error_description: description.into(),
            status: 400,
        }
    }

    pub fn invalid_client(description: impl Into<String>) -> Self {
        Self {
            error: "invalid_client",
            error_description: description.into(),
            status: 401,
        }
    }

    pub fn invalid_grant(description: impl Into<String>) -> Self {
        Self {
            error: "invalid_grant",
            error_description: description.into(),
            status: 400,
        }
    }

    pub fn invalid_scope(description: impl Into<String>) -> Self {
        Self {
            error: "invalid_scope",
            error_description: description.into(),
            status: 400,
        }
    }

    pub fn invalid_target(description: impl Into<String>) -> Self {
        Self {
            error: "invalid_target",
            error_description: description.into(),
            status: 400,
        }
    }

    pub fn unsupported_grant_type(description: impl Into<String>) -> Self {
        Self {
            error: "unsupported_grant_type",
            error_description: description.into(),
            status: 400,
        }
    }

    pub fn invalid_redirect_uri(description: impl Into<String>) -> Self {
        Self {
            error: "invalid_redirect_uri",
            error_description: description.into(),
            status: 400,
        }
    }

    pub fn invalid_client_metadata(description: impl Into<String>) -> Self {
        Self {
            error: "invalid_client_metadata",
            error_description: description.into(),
            status: 400,
        }
    }
}

/// Generates a 256-bit CSPRNG opaque token with a domain prefix.
pub fn generate_secret(prefix: &str) -> laravel::Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| laravel::Error::msg(format!("CSPRNG failure: {e}")))?;
    Ok(format!("{prefix}{}", URL_SAFE_NO_PAD.encode(bytes)))
}

/// Verifies PKCE S256 (`BASE64URL-NOPAD(SHA256(verifier)) == challenge`) in constant time.
pub fn verify_pkce_s256(verifier: &str, expected_challenge: &str) -> bool {
    // RFC 7636: verifier length 43..=128 characters from unreserved URI set.
    if !(43..=128).contains(&verifier.len())
        || !verifier
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'))
    {
        return false;
    }
    let computed = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    bool::from(computed.as_bytes().ct_eq(expected_challenge.as_bytes()))
}

pub fn parse_scope_list(raw: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for token in raw.split_whitespace() {
        if !token.is_empty() && seen.insert(token.to_owned()) {
            out.push(token.to_owned());
        }
    }
    out
}

pub fn is_valid_s256_challenge(challenge: &str) -> bool {
    // Base64url-nopad of 32 bytes is always 43 chars.
    challenge.len() == 43
        && challenge
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
