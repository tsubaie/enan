use std::collections::{BTreeSet, HashMap};

use laravel::cache;
use laravel::db::{self, Json};
use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::actions::oauth::clients;
use crate::actions::oauth::{generate_secret, is_valid_s256_challenge, parse_scope_list};
use crate::config::mcp::{
    Mcp, McpDomain, SCOPE_ADMIN_READ, SCOPE_ADMIN_WRITE, SCOPE_DELETE, SCOPE_OFFLINE_ACCESS, SCOPE_READ, SCOPE_WRITE,
    ValidatedMcpConfig, redirect_uri_matches,
};
use crate::models::{
    LoginSession, McpApproval, McpApprovalState, OAuthAccessToken, OAuthAuthorizationCode, OAuthClient,
    OAuthClientType, OAuthGrant, OAuthRefreshToken, User,
};
use crate::support::digest::sha256;

const PENDING_CACHE_PREFIX: &str = "mcp:oauth:pending:";
const PENDING_TTL_MINUTES: i64 = 10;

#[derive(Clone, Debug)]
pub struct AuthorizeParams {
    pub client_id: String,
    pub redirect_uri: String,
    pub response_type: String,
    pub code_challenge: String,
    pub code_challenge_method: String,
    pub resources: Vec<String>,
    pub scope: Option<String>,
    pub state: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingAuthorization {
    pub handle: String,
    pub session_binding: String,
    pub client_db_id: Uuid,
    pub client_id: String,
    pub client_name: String,
    pub client_type: OAuthClientType,
    pub redirect_uri: String,
    pub resource: String,
    pub code_challenge: String,
    pub requested_scopes: Vec<String>,
    pub state: Option<String>,
    pub expires_at: Timestamp,
}

#[derive(Debug)]
pub enum AuthorizeValidation {
    /// Client or redirect URI is untrusted/invalid: MUST render a local 400 error, never redirect.
    LocalError(&'static str),
    /// Client & redirect URI are validated, so OAuth errors redirect to `redirect_uri` with `state`.
    RedirectError {
        redirect_uri: String,
        error: &'static str,
        error_description: &'static str,
        state: Option<String>,
    },
    Ready {
        client: Box<OAuthClient>,
        redirect_uri: String,
        resource: String,
        code_challenge: String,
        requested_scopes: Vec<String>,
        state: Option<String>,
    },
}

/// Validates an incoming `GET /oauth/authorize` request per OAuth 2.1 + RFC 8707 + RFC 7636.
pub async fn validate_authorize_request(
    cfg: &ValidatedMcpConfig,
    params: &AuthorizeParams,
) -> laravel::Result<AuthorizeValidation> {
    if params.client_id.trim().is_empty() || params.redirect_uri.trim().is_empty() {
        return Ok(AuthorizeValidation::LocalError(
            "client_id and redirect_uri are required.",
        ));
    }

    let Some(client) = clients::find_active(params.client_id.trim()).await? else {
        return Ok(AuthorizeValidation::LocalError("Unknown or disabled OAuth client."));
    };

    let is_native = client.client_type == OAuthClientType::Native;
    if !redirect_uri_matches(&client.redirect_uris.0, params.redirect_uri.trim(), is_native) {
        return Ok(AuthorizeValidation::LocalError(
            "redirect_uri is not registered for this client.",
        ));
    }
    let redirect_uri = params.redirect_uri.trim().to_owned();
    let state = params.state.clone();

    if params.response_type != "code" {
        return Ok(AuthorizeValidation::RedirectError {
            redirect_uri,
            error: "unsupported_response_type",
            error_description: "Only response_type=code is supported.",
            state,
        });
    }

    if params.code_challenge_method != "S256" || !is_valid_s256_challenge(params.code_challenge.trim()) {
        return Ok(AuthorizeValidation::RedirectError {
            redirect_uri,
            error: "invalid_request",
            error_description: "PKCE with code_challenge_method=S256 is required.",
            state,
        });
    }

    // RFC 8707: validate exact resource target on authorization; reject missing, foreign or multiple targets.
    if params.resources.len() != 1 || params.resources[0].trim() != cfg.resource {
        return Ok(AuthorizeValidation::RedirectError {
            redirect_uri,
            error: "invalid_target",
            error_description: "The resource parameter must match this workspace's exact MCP endpoint.",
            state,
        });
    }

    let requested_scopes = match params.scope.as_deref() {
        Some(raw) if !raw.trim().is_empty() => {
            let parsed = parse_scope_list(raw);
            for scope in &parsed {
                if !cfg.enabled_authz_scopes.iter().any(|s| s == scope) {
                    return Ok(AuthorizeValidation::RedirectError {
                        redirect_uri,
                        error: "invalid_scope",
                        error_description: "One or more requested scopes are not enabled.",
                        state,
                    });
                }
            }
            parsed
        }
        _ => cfg.challenge_scopes.clone(),
    };

    if requested_scopes.is_empty() {
        return Ok(AuthorizeValidation::RedirectError {
            redirect_uri,
            error: "invalid_scope",
            error_description: "At least one scope must be requested.",
            state,
        });
    }

    Ok(AuthorizeValidation::Ready {
        client: Box::new(client),
        redirect_uri,
        resource: cfg.resource.clone(),
        code_challenge: params.code_challenge.trim().to_owned(),
        requested_scopes,
        state,
    })
}

pub async fn store_pending(
    client: &OAuthClient,
    redirect_uri: String,
    resource: String,
    code_challenge: String,
    requested_scopes: Vec<String>,
    state: Option<String>,
    session_binding: String,
) -> laravel::Result<PendingAuthorization> {
    let handle = generate_secret("oa_")?;
    let pending = PendingAuthorization {
        handle: handle.clone(),
        session_binding,
        client_db_id: client.id,
        client_id: client.client_id.clone(),
        client_name: client.client_name.clone(),
        client_type: client.client_type,
        redirect_uri,
        resource,
        code_challenge,
        requested_scopes,
        state,
        expires_at: laravel::now().timestamp() + PENDING_TTL_MINUTES.minutes(),
    };

    cache::put(
        &format!("{PENDING_CACHE_PREFIX}{handle}"),
        &pending,
        PENDING_TTL_MINUTES.minutes(),
    )
    .await?;

    Ok(pending)
}

pub async fn get_pending(handle: &str) -> laravel::Result<Option<PendingAuthorization>> {
    let Some(pending): Option<PendingAuthorization> = cache::get(&format!("{PENDING_CACHE_PREFIX}{handle}")).await?
    else {
        return Ok(None);
    };

    if pending.expires_at <= laravel::now().timestamp() {
        cache::forget(&format!("{PENDING_CACHE_PREFIX}{handle}")).await?;
        return Ok(None);
    }

    Ok(Some(pending))
}

pub async fn consume_pending(handle: &str, binding: Option<&str>) -> laravel::Result<Option<PendingAuthorization>> {
    let Some(pending) = get_pending(handle).await? else {
        return Ok(None);
    };
    // Only the bound browser may claim the request, once across all replicas.
    if binding != Some(pending.session_binding.as_str())
        || !cache::add(
            &format!("mcp:oauth:claimed:{handle}"),
            true,
            PENDING_TTL_MINUTES.minutes(),
        )
        .await?
    {
        return Ok(None);
    }
    cache::forget(&format!("{PENDING_CACHE_PREFIX}{handle}")).await?;
    Ok(Some(pending))
}

/// Computes the scopes that `user` is eligible to grant out of `requested_scopes`.
pub fn eligible_scopes(cfg: &ValidatedMcpConfig, user: &User, requested: &[String]) -> Vec<String> {
    requested
        .iter()
        .filter(|scope| {
            if !cfg.enabled_authz_scopes.iter().any(|s| s == *scope) {
                return false;
            }
            match scope.as_str() {
                SCOPE_ADMIN_READ | SCOPE_ADMIN_WRITE => user.is_admin(),
                SCOPE_OFFLINE_ACCESS => cfg.allow_offline_access,
                _ => true,
            }
        })
        .cloned()
        .collect()
}

/// Computes `requested ∩ eligible ∩ selected` and normalizes implied scope hierarchy (`D -> W -> R`, `M -> A -> R`).
pub fn resolve_granted_scopes(
    cfg: &ValidatedMcpConfig,
    user: &User,
    requested: &[String],
    selected: &[String],
) -> Vec<String> {
    let eligible_list = eligible_scopes(cfg, user, requested);
    let eligible: BTreeSet<&str> = eligible_list.iter().map(String::as_str).collect();
    let chosen: BTreeSet<&str> = selected.iter().map(String::as_str).collect();

    let mut granted: BTreeSet<String> = eligible
        .intersection(&chosen)
        .map(|scope| (*scope).to_owned())
        .collect();

    // Never grant a higher tier whose prerequisite was not also eligible & granted.
    if granted.contains(SCOPE_DELETE) && (!granted.contains(SCOPE_WRITE) || !granted.contains(SCOPE_READ)) {
        granted.remove(SCOPE_DELETE);
    }
    if granted.contains(SCOPE_WRITE) && !granted.contains(SCOPE_READ) {
        granted.remove(SCOPE_WRITE);
    }
    if granted.contains(SCOPE_ADMIN_WRITE) && (!granted.contains(SCOPE_ADMIN_READ) || !granted.contains(SCOPE_READ)) {
        granted.remove(SCOPE_ADMIN_WRITE);
    }
    if granted.contains(SCOPE_ADMIN_READ) && !granted.contains(SCOPE_READ) {
        granted.remove(SCOPE_ADMIN_READ);
    }

    // Keep deterministic order matching `cfg.enabled_authz_scopes`.
    cfg.enabled_authz_scopes
        .iter()
        .filter(|s| granted.contains(*s))
        .cloned()
        .collect()
}

/// Approves consent, persists `OAuthGrant` + single-use `OAuthAuthorizationCode`, and returns the raw code.
pub async fn approve_consent(
    cfg: &ValidatedMcpConfig,
    user: &User,
    pending: &PendingAuthorization,
    selected_scopes: &[String],
    selected_domains: &[McpDomain],
) -> laravel::Result<Result<(OAuthGrant, String), &'static str>> {
    if !user.is_active {
        return Ok(Err("inactive_user"));
    }

    let granted_scopes = resolve_granted_scopes(cfg, user, &pending.requested_scopes, selected_scopes);
    let has_resource_scope = granted_scopes.iter().any(|s| s != SCOPE_OFFLINE_ACCESS);
    if !has_resource_scope {
        return Ok(Err("no_scopes_selected"));
    }

    let domains: Vec<String> = {
        let allowed: BTreeSet<McpDomain> = selected_domains
            .iter()
            .copied()
            .filter(|d| cfg.enabled_domains.contains(d))
            .collect();
        if allowed.is_empty() {
            return Ok(Err("no_domains_selected"));
        }
        allowed.into_iter().map(|d| d.as_str().to_owned()).collect()
    };

    let mcp_cfg = Mcp::current();
    let now = laravel::now().timestamp();
    let grant_expires_at = now + (mcp_cfg.refresh_token_ttl_days as i64 * 24).hours();
    let code_expires_at = now + (mcp_cfg.auth_code_ttl_seconds as i64).seconds();
    let raw_code = generate_secret("enan_code_")?;
    let code_digest = sha256(&raw_code);

    let grant = db::transaction(async |_| {
        let Some(live_user) = User::query()
            .filter(User::id.eq(user.id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(None);
        };
        if !live_user.is_active {
            return Ok(None);
        }

        let grant = create!(OAuthGrant {
            user_id: live_user.id,
            client_id: pending.client_db_id,
            resource: pending.resource.as_str(),
            scopes: Json(granted_scopes.clone()),
            selected_domains: Json(domains.clone()),
            consented_at: now,
            expires_at: grant_expires_at,
        })
        .await?;

        create!(OAuthAuthorizationCode {
            code_digest: code_digest.as_str(),
            grant_id: grant.id,
            redirect_uri: pending.redirect_uri.as_str(),
            code_challenge: pending.code_challenge.as_str(),
            issued_at: now,
            expires_at: code_expires_at,
        })
        .await?;

        Ok(Some(grant))
    })
    .await?;

    match grant {
        Some(grant) => Ok(Ok((grant, raw_code))),
        None => Ok(Err("inactive_user")),
    }
}

/// Builds an OAuth callback redirect URL with query parameters without touching existing path/host.
pub fn build_callback_url(base_redirect_uri: &str, params: &[(&str, &str)]) -> laravel::Result<String> {
    let mut url = Url::parse(base_redirect_uri).map_err(|_| laravel::Error::msg("Invalid redirect URI"))?;
    {
        let mut pairs = url.query_pairs_mut();
        for (key, value) in params {
            pairs.append_pair(key, value);
        }
    }
    Ok(url.into())
}

#[derive(Debug, Serialize)]
pub struct ConnectedApp {
    pub id: Uuid,
    pub client_name: String,
    pub client_type: OAuthClientType,
    pub scopes: Vec<String>,
    pub selected_domains: Vec<String>,
    pub consented_at: Timestamp,
    pub expires_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
    pub offline_access: bool,
}

pub async fn list_for_user(user_id: Uuid) -> laravel::Result<Vec<ConnectedApp>> {
    let now = laravel::now().timestamp();
    let grants = OAuthGrant::query()
        .filter(OAuthGrant::user_id.eq(user_id) & OAuthGrant::revoked_at.is_null() & OAuthGrant::expires_at.gt(now))
        .order_by(OAuthGrant::consented_at.desc())
        .get()
        .await?;

    if grants.is_empty() {
        return Ok(Vec::new());
    }

    let client_ids: Vec<Uuid> = grants.iter().map(|g| g.client_id).collect();
    let clients: HashMap<Uuid, OAuthClient> = OAuthClient::query()
        .filter(OAuthClient::id.is_in(client_ids))
        .get()
        .await?
        .into_iter()
        .map(|c| (c.id, c))
        .collect();

    Ok(grants
        .into_iter()
        .filter_map(|grant| {
            let client = clients.get(&grant.client_id)?;
            let offline_access = grant.scopes.0.iter().any(|s| s == SCOPE_OFFLINE_ACCESS);
            Some(ConnectedApp {
                id: grant.id,
                client_name: client.client_name.clone(),
                client_type: client.client_type,
                scopes: grant.scopes.0,
                selected_domains: grant.selected_domains.0,
                consented_at: grant.consented_at,
                expires_at: grant.expires_at,
                last_used_at: grant.last_used_at,
                offline_access,
            })
        })
        .collect())
}

/// Immediately revokes one grant and all its tokens, codes, and pending approvals.
pub async fn revoke_grant(grant_id: Uuid, user_id: Uuid) -> laravel::Result<bool> {
    let now = laravel::now().timestamp();
    db::transaction(async |_| {
        let updated = OAuthGrant::query()
            .filter(OAuthGrant::id.eq(grant_id) & OAuthGrant::user_id.eq(user_id) & OAuthGrant::revoked_at.is_null())
            .update()
            .revoked_at(now)
            .await?;

        if updated == 0 {
            return Ok(false);
        }

        revoke_grant_children(&[grant_id], now).await?;
        Ok(true)
    })
    .await
}

/// Revokes all active MCP/OAuth grants, tokens, codes, and approvals for a user (used on deactivation & recovery).
pub async fn revoke_for_user(user_id: Uuid) -> laravel::Result<u64> {
    let now = laravel::now().timestamp();
    let grants = OAuthGrant::query()
        .filter(OAuthGrant::user_id.eq(user_id) & OAuthGrant::revoked_at.is_null())
        .get()
        .await?;

    if grants.is_empty() {
        return Ok(0);
    }

    let grant_ids: Vec<Uuid> = grants.iter().map(|g| g.id).collect();
    let count = OAuthGrant::query()
        .filter(OAuthGrant::id.is_in(grant_ids.clone()) & OAuthGrant::revoked_at.is_null())
        .update()
        .revoked_at(now)
        .await?;

    revoke_grant_children(&grant_ids, now).await?;
    Ok(count)
}

async fn revoke_grant_children(grant_ids: &[Uuid], now: Timestamp) -> laravel::Result<()> {
    if grant_ids.is_empty() {
        return Ok(());
    }
    OAuthAccessToken::query()
        .filter(OAuthAccessToken::grant_id.is_in(grant_ids.to_vec()) & OAuthAccessToken::revoked_at.is_null())
        .update()
        .revoked_at(now)
        .await?;

    OAuthRefreshToken::query()
        .filter(OAuthRefreshToken::grant_id.is_in(grant_ids.to_vec()) & OAuthRefreshToken::revoked_at.is_null())
        .update()
        .revoked_at(now)
        .await?;

    OAuthAuthorizationCode::query()
        .filter(
            OAuthAuthorizationCode::grant_id.is_in(grant_ids.to_vec()) & OAuthAuthorizationCode::consumed_at.is_null(),
        )
        .update()
        .consumed_at(now)
        .await?;

    McpApproval::query()
        .filter(
            McpApproval::grant_id.is_in(grant_ids.to_vec())
                & McpApproval::state.is_in(vec![McpApprovalState::Pending, McpApprovalState::Approved]),
        )
        .update()
        .state(McpApprovalState::Denied)
        .decided_at(now)
        .review_payload(None::<String>)
        .await?;

    Ok(())
}

/// Invalidates all restored OAuth grants, codes, access/refresh token families, pending logins,
/// approvals, and cached transient state after a database backup restore.
pub async fn invalidate_after_restore() -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    db::transaction(async |_| {
        OAuthGrant::query()
            .filter(OAuthGrant::revoked_at.is_null())
            .update()
            .revoked_at(now)
            .await?;

        OAuthAccessToken::query()
            .filter(OAuthAccessToken::revoked_at.is_null())
            .update()
            .revoked_at(now)
            .await?;

        OAuthRefreshToken::query()
            .filter(OAuthRefreshToken::revoked_at.is_null())
            .update()
            .revoked_at(now)
            .await?;

        OAuthAuthorizationCode::query()
            .filter(OAuthAuthorizationCode::consumed_at.is_null())
            .update()
            .consumed_at(now)
            .await?;

        McpApproval::query()
            .filter(McpApproval::state.is_in(vec![McpApprovalState::Pending, McpApprovalState::Approved]))
            .update()
            .state(McpApprovalState::Denied)
            .decided_at(now)
            .review_payload(None::<String>)
            .await?;

        LoginSession::query().delete().await?;
        Ok(())
    })
    .await?;

    laravel::cache::flush().await
}
