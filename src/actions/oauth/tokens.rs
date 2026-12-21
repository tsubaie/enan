use std::collections::BTreeSet;

use laravel::db::{self, Json};
use laravel::model::create;
use laravel::str::{self, Uuid};
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;

use crate::actions::oauth::{McpPrincipal, OAuthError, generate_secret, parse_scope_list, verify_pkce_s256};
use crate::config::mcp::{Mcp, McpDomain, SCOPE_OFFLINE_ACCESS, ValidatedMcpConfig};
use crate::models::{
    McpApproval, McpApprovalState, McpWriteReceipt, OAuthAccessToken, OAuthAuthorizationCode, OAuthClient, OAuthGrant,
    OAuthRefreshToken, User,
};
use crate::support::digest::sha256;

#[derive(Debug)]
pub struct AuthCodeExchangeInput {
    pub client_id: String,
    pub code: String,
    pub redirect_uri: String,
    pub code_verifier: String,
    pub resources: Vec<String>,
}

#[derive(Debug)]
pub struct RefreshExchangeInput {
    pub client_id: String,
    pub refresh_token: String,
    pub scope: Option<String>,
    pub resources: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct TokenResponse {
    pub access_token: String,
    pub token_type: &'static str,
    pub expires_in: i64,
    pub scope: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
}

/// Exchanges a single-use authorization code for an access token (and optional refresh token if `offline_access`).
pub async fn exchange_authorization_code(
    cfg: &ValidatedMcpConfig,
    input: AuthCodeExchangeInput,
) -> laravel::Result<Result<TokenResponse, OAuthError>> {
    if input.client_id.trim().is_empty()
        || input.code.trim().is_empty()
        || input.redirect_uri.trim().is_empty()
        || input.code_verifier.trim().is_empty()
    {
        return Ok(Err(OAuthError::invalid_request(
            "client_id, code, redirect_uri, and code_verifier are required.",
        )));
    }

    // RFC 8707: reject missing, foreign, or multiple resource targets with invalid_target.
    if input.resources.len() != 1 || input.resources[0].trim() != cfg.resource {
        return Ok(Err(OAuthError::invalid_target(
            "The resource parameter must match this workspace's exact MCP endpoint.",
        )));
    }

    let code_digest = sha256(input.code.trim());
    let now = laravel::now().timestamp();
    let mcp_cfg = Mcp::current();
    let access_ttl = (mcp_cfg.access_token_ttl_seconds as i64).seconds();
    let raw_access = generate_secret("enan_at_")?;
    let access_digest = sha256(&raw_access);
    let raw_refresh = generate_secret("enan_rt_")?;
    let refresh_digest = sha256(&raw_refresh);

    db::transaction(async |_| {
        let Some(code_row) = OAuthAuthorizationCode::query()
            .filter(OAuthAuthorizationCode::code_digest.eq(&code_digest))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(Err(OAuthError::invalid_grant("Authorization code is invalid.")));
        };

        let Some(grant) = OAuthGrant::query()
            .filter(OAuthGrant::id.eq(code_row.grant_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(Err(OAuthError::invalid_grant("Grant no longer exists.")));
        };

        let Some(client) = OAuthClient::query()
            .filter(OAuthClient::id.eq(grant.client_id))
            .first()
            .await?
        else {
            return Ok(Err(OAuthError::invalid_client("Client not found.")));
        };

        if client.disabled_at.is_some() || client.client_id != input.client_id.trim() {
            return Ok(Err(OAuthError::invalid_grant("Client mismatch.")));
        }

        // Code replay detection (RFC 9700): if already consumed, revoke grant tokens and fail.
        if code_row.consumed_at.is_some() {
            revoke_grant_tokens(grant.id, now).await?;
            return Ok(Err(OAuthError::invalid_grant(
                "Authorization code has already been used.",
            )));
        }

        if code_row.expires_at <= now {
            return Ok(Err(OAuthError::invalid_grant("Authorization code has expired.")));
        }

        if code_row.redirect_uri != input.redirect_uri.trim() {
            return Ok(Err(OAuthError::invalid_grant("redirect_uri mismatch.")));
        }

        if grant.resource != cfg.resource {
            return Ok(Err(OAuthError::invalid_target("Resource mismatch.")));
        }

        if !verify_pkce_s256(input.code_verifier.trim(), &code_row.code_challenge) {
            return Ok(Err(OAuthError::invalid_grant("PKCE verification failed.")));
        }

        if grant.revoked_at.is_some() || grant.expires_at <= now {
            return Ok(Err(OAuthError::invalid_grant("Grant is no longer active.")));
        }

        // Serialize issuance against concurrent deactivation in `actions::users::update`.
        let Some(user) = User::query()
            .filter(User::id.eq(grant.user_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(Err(OAuthError::invalid_grant("User not found.")));
        };
        if !user.is_active {
            return Ok(Err(OAuthError::invalid_grant("User account is inactive.")));
        }

        OAuthAuthorizationCode::query()
            .filter(OAuthAuthorizationCode::id.eq(code_row.id))
            .update()
            .consumed_at(now)
            .await?;

        let family_id = str::uuid7();
        let access_expires_at = (now + access_ttl).min(grant.expires_at);
        let granted_scopes = grant.scopes.0.clone();
        let has_offline = granted_scopes.iter().any(|s| s == SCOPE_OFFLINE_ACCESS);

        create!(OAuthAccessToken {
            token_digest: access_digest.as_str(),
            grant_id: grant.id,
            family_id: family_id,
            scopes: Json(granted_scopes.clone()),
            issued_at: now,
            expires_at: access_expires_at,
        })
        .await?;

        let issued_refresh = if has_offline && cfg.allow_offline_access {
            create!(OAuthRefreshToken {
                token_digest: refresh_digest.as_str(),
                grant_id: grant.id,
                family_id: family_id,
                scopes: Json(granted_scopes.clone()),
                issued_at: now,
                expires_at: grant.expires_at,
            })
            .await?;
            Some(raw_refresh)
        } else {
            None
        };

        OAuthGrant::query()
            .filter(OAuthGrant::id.eq(grant.id))
            .update()
            .last_used_at(now)
            .await?;
        OAuthClient::query()
            .filter(OAuthClient::id.eq(client.id))
            .update()
            .last_used_at(now)
            .await?;

        Ok(Ok(TokenResponse {
            access_token: raw_access,
            token_type: "Bearer",
            expires_in: (access_expires_at.as_second() - now.as_second()).max(1),
            scope: granted_scopes.join(" "),
            refresh_token: issued_refresh,
        }))
    })
    .await
}

/// Exchanges a refresh token with single-use rotation serialized by family; replay revokes the entire family.
pub async fn exchange_refresh_token(
    cfg: &ValidatedMcpConfig,
    input: RefreshExchangeInput,
) -> laravel::Result<Result<TokenResponse, OAuthError>> {
    if input.client_id.trim().is_empty() || input.refresh_token.trim().is_empty() {
        return Ok(Err(OAuthError::invalid_request(
            "client_id and refresh_token are required.",
        )));
    }

    if input.resources.len() > 1 {
        return Ok(Err(OAuthError::invalid_target(
            "Multiple resource parameters are not supported.",
        )));
    }
    if let Some(res) = input.resources.first()
        && res.trim() != cfg.resource
    {
        return Ok(Err(OAuthError::invalid_target(
            "The resource parameter must match the grant's exact MCP resource.",
        )));
    }

    let token_digest = sha256(input.refresh_token.trim());
    let now = laravel::now().timestamp();
    let mcp_cfg = Mcp::current();
    let access_ttl = (mcp_cfg.access_token_ttl_seconds as i64).seconds();
    let raw_access = generate_secret("enan_at_")?;
    let access_digest = sha256(&raw_access);
    let raw_refresh = generate_secret("enan_rt_")?;
    let refresh_digest = sha256(&raw_refresh);

    db::transaction(async |_| {
        let Some(token_lookup) =
            OAuthRefreshToken::first_where(OAuthRefreshToken::token_digest.eq(&token_digest)).await?
        else {
            return Ok(Err(OAuthError::invalid_grant("Refresh token is invalid.")));
        };

        // Serialize all operations in the same grant/family by locking the grant row first, then the token row.
        let Some(grant) = OAuthGrant::query()
            .filter(OAuthGrant::id.eq(token_lookup.grant_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(Err(OAuthError::invalid_grant("Grant not found.")));
        };

        let Some(token_row) = OAuthRefreshToken::query()
            .filter(OAuthRefreshToken::id.eq(token_lookup.id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(Err(OAuthError::invalid_grant("Refresh token is invalid.")));
        };

        let Some(client) = OAuthClient::query()
            .filter(OAuthClient::id.eq(grant.client_id))
            .first()
            .await?
        else {
            return Ok(Err(OAuthError::invalid_client("Client not found.")));
        };

        if client.disabled_at.is_some() || client.client_id != input.client_id.trim() {
            return Ok(Err(OAuthError::invalid_grant("Client mismatch.")));
        }

        // Reuse of a consumed refresh token revokes the entire family (including the winner's replacement!).
        if token_row.consumed_at.is_some() {
            revoke_family(token_row.family_id, now).await?;
            return Ok(Err(OAuthError::invalid_grant(
                "Refresh token has already been used; token family revoked.",
            )));
        }

        if token_row.revoked_at.is_some() || token_row.expires_at <= now {
            return Ok(Err(OAuthError::invalid_grant("Refresh token is expired or revoked.")));
        }

        if grant.revoked_at.is_some() || grant.expires_at <= now || grant.resource != cfg.resource {
            return Ok(Err(OAuthError::invalid_grant("Grant is no longer active.")));
        }

        let Some(user) = User::query()
            .filter(User::id.eq(grant.user_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Ok(Err(OAuthError::invalid_grant("User not found.")));
        };
        if !user.is_active {
            return Ok(Err(OAuthError::invalid_grant("User account is inactive.")));
        }

        // Narrowing scope is permitted; widening is strictly rejected with invalid_scope.
        let current_scopes = token_row.scopes.0.clone();
        let next_scopes = match input.scope.as_deref() {
            Some(raw) if !raw.trim().is_empty() => {
                let requested = parse_scope_list(raw);
                let allowed: BTreeSet<&str> = current_scopes.iter().map(String::as_str).collect();
                if requested.is_empty() || requested.iter().any(|s| !allowed.contains(s.as_str())) {
                    return Ok(Err(OAuthError::invalid_scope(
                        "Requested scope exceeds previously granted scope.",
                    )));
                }
                requested
            }
            _ => current_scopes,
        };

        let access_expires_at = (now + access_ttl).min(grant.expires_at);
        let new_refresh = create!(OAuthRefreshToken {
            token_digest: refresh_digest.as_str(),
            grant_id: grant.id,
            family_id: token_row.family_id,
            parent_id: token_row.id,
            scopes: Json(next_scopes.clone()),
            issued_at: now,
            expires_at: token_row.expires_at,
        })
        .await?;

        OAuthRefreshToken::query()
            .filter(OAuthRefreshToken::id.eq(token_row.id))
            .update()
            .consumed_at(now)
            .replaced_by_id(new_refresh.id)
            .await?;

        create!(OAuthAccessToken {
            token_digest: access_digest.as_str(),
            grant_id: grant.id,
            family_id: token_row.family_id,
            scopes: Json(next_scopes.clone()),
            issued_at: now,
            expires_at: access_expires_at,
        })
        .await?;

        OAuthGrant::query()
            .filter(OAuthGrant::id.eq(grant.id))
            .update()
            .last_used_at(now)
            .await?;
        OAuthClient::query()
            .filter(OAuthClient::id.eq(client.id))
            .update()
            .last_used_at(now)
            .await?;

        Ok(Ok(TokenResponse {
            access_token: raw_access,
            token_type: "Bearer",
            expires_in: (access_expires_at.as_second() - now.as_second()).max(1),
            scope: next_scopes.join(" "),
            refresh_token: Some(raw_refresh),
        }))
    })
    .await
}

/// Verifies an incoming `Authorization: Bearer` token on every request and loads the live active User.
pub async fn verify_bearer_token(
    cfg: &ValidatedMcpConfig,
    raw_token: &str,
) -> laravel::Result<Option<(User, McpPrincipal)>> {
    if raw_token.is_empty() || raw_token.len() > 256 {
        return Ok(None);
    }

    let digest = sha256(raw_token);
    let now = laravel::now().timestamp();

    let Some(token) = OAuthAccessToken::first_where(
        OAuthAccessToken::token_digest.eq(&digest)
            & OAuthAccessToken::revoked_at.is_null()
            & OAuthAccessToken::expires_at.gt(now),
    )
    .await?
    else {
        return Ok(None);
    };

    let Some(grant) = OAuthGrant::first_where(
        OAuthGrant::id.eq(token.grant_id)
            & OAuthGrant::revoked_at.is_null()
            & OAuthGrant::expires_at.gt(now)
            & OAuthGrant::resource.eq(&cfg.resource),
    )
    .await?
    else {
        return Ok(None);
    };

    let Some(client) =
        OAuthClient::first_where(OAuthClient::id.eq(grant.client_id) & OAuthClient::disabled_at.is_null()).await?
    else {
        return Ok(None);
    };

    let Some(user) = User::first_where(User::id.eq(grant.user_id) & User::is_active.eq(true)).await? else {
        return Ok(None);
    };

    let scopes: BTreeSet<String> = token.scopes.0.into_iter().collect();
    let selected_domains: BTreeSet<McpDomain> = grant
        .selected_domains
        .0
        .iter()
        .filter_map(|name| McpDomain::parse(name))
        .collect();

    // Update last_used_at best-effort when older than 60s to avoid hot-row write amplification.
    if grant
        .last_used_at
        .is_none_or(|at| now.as_second() - at.as_second() >= 60)
    {
        let _ = OAuthGrant::query()
            .filter(OAuthGrant::id.eq(grant.id))
            .update()
            .last_used_at(now)
            .await;
    }

    let principal = McpPrincipal {
        user_id: user.id,
        grant_id: grant.id,
        client_db_id: client.id,
        client_id: client.client_id,
        client_name: client.client_name,
        client_type: client.client_type,
        resource: grant.resource,
        scopes,
        selected_domains,
    };

    Ok(Some((user, principal)))
}

/// RFC 7009 revocation endpoint: revokes token family/grant for matching client without disclosing existence.
pub async fn revoke_token(client_id: &str, raw_token: &str) -> laravel::Result<()> {
    if client_id.trim().is_empty() || raw_token.trim().is_empty() {
        return Ok(());
    }

    let Some(client) = OAuthClient::first_where(OAuthClient::client_id.eq(client_id.trim())).await? else {
        return Ok(());
    };

    let digest = sha256(raw_token.trim());
    let now = laravel::now().timestamp();

    db::transaction(async |_| {
        if let Some(refresh) = OAuthRefreshToken::first_where(OAuthRefreshToken::token_digest.eq(&digest)).await?
            && let Some(grant) =
                OAuthGrant::first_where(OAuthGrant::id.eq(refresh.grant_id) & OAuthGrant::client_id.eq(client.id))
                    .await?
        {
            revoke_family(refresh.family_id, now).await?;
            OAuthGrant::query()
                .filter(OAuthGrant::id.eq(grant.id) & OAuthGrant::revoked_at.is_null())
                .update()
                .revoked_at(now)
                .await?;
            return Ok(());
        }

        if let Some(access) = OAuthAccessToken::first_where(OAuthAccessToken::token_digest.eq(&digest)).await?
            && let Some(grant) =
                OAuthGrant::first_where(OAuthGrant::id.eq(access.grant_id) & OAuthGrant::client_id.eq(client.id))
                    .await?
        {
            revoke_family(access.family_id, now).await?;
            OAuthGrant::query()
                .filter(OAuthGrant::id.eq(grant.id) & OAuthGrant::revoked_at.is_null())
                .update()
                .revoked_at(now)
                .await?;
        }

        Ok(())
    })
    .await
}

async fn revoke_family(family_id: Uuid, now: Timestamp) -> laravel::Result<()> {
    OAuthAccessToken::query()
        .filter(OAuthAccessToken::family_id.eq(family_id) & OAuthAccessToken::revoked_at.is_null())
        .update()
        .revoked_at(now)
        .await?;

    OAuthRefreshToken::query()
        .filter(OAuthRefreshToken::family_id.eq(family_id) & OAuthRefreshToken::revoked_at.is_null())
        .update()
        .revoked_at(now)
        .await?;

    Ok(())
}

async fn revoke_grant_tokens(grant_id: Uuid, now: Timestamp) -> laravel::Result<()> {
    OAuthAccessToken::query()
        .filter(OAuthAccessToken::grant_id.eq(grant_id) & OAuthAccessToken::revoked_at.is_null())
        .update()
        .revoked_at(now)
        .await?;

    OAuthRefreshToken::query()
        .filter(OAuthRefreshToken::grant_id.eq(grant_id) & OAuthRefreshToken::revoked_at.is_null())
        .update()
        .revoked_at(now)
        .await?;

    Ok(())
}

/// Prunes expired MCP & OAuth rows while keeping spent refresh token digests until family expiry.
pub async fn prune_expired() -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let mcp_cfg = Mcp::current();

    OAuthAuthorizationCode::query()
        .filter(OAuthAuthorizationCode::expires_at.lt(now))
        .delete()
        .await?;

    OAuthAccessToken::query()
        .filter(OAuthAccessToken::expires_at.lt(now))
        .delete()
        .await?;

    // Spent refresh tokens are retained through family expiry (`expires_at`) for replay detection.
    OAuthRefreshToken::query()
        .filter(OAuthRefreshToken::expires_at.lt(now))
        .delete()
        .await?;

    McpWriteReceipt::query()
        .filter(McpWriteReceipt::expires_at.lt(now))
        .delete()
        .await?;

    // Purge review payloads on expired pending/approved approvals, and delete stale records after 24h.
    McpApproval::query()
        .filter(McpApproval::expires_at.lt(now) & McpApproval::review_payload.is_not_null())
        .update()
        .review_payload(None::<String>)
        .await?;

    McpApproval::query()
        .filter(
            McpApproval::expires_at.lt(now - 24.hours())
                | (McpApproval::state.is_in(vec![McpApprovalState::Consumed, McpApprovalState::Denied])
                    & McpApproval::updated_at.lt(now - 24.hours())),
        )
        .delete()
        .await?;

    let unused_cutoff = now - (mcp_cfg.dcr_unused_ttl_days as i64 * 24).hours();
    OAuthClient::query()
        .filter(OAuthClient::last_used_at.is_null() & OAuthClient::created_at.lt(unused_cutoff))
        .delete()
        .await?;

    Ok(())
}
