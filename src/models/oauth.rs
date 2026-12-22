use laravel::auth::{Access, policy};
use laravel::db::{Condition, Json};
use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

/// An app that registered itself to connect (MCP-B04). Its name is its own claim.
#[model(table = "oauth_clients")]
pub struct OAuthClient {
    pub id: Uuid,
    pub name: String,
    pub redirect_uris: Json<Vec<String>>,
    pub last_used_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[has_many(foreign_key = "client_id")]
    pub grants: HasMany<OAuthGrant>,
}

/// A member's connection to one app. Ending it ends every token issued under it.
#[model(table = "oauth_grants")]
pub struct OAuthGrant {
    pub id: Uuid,
    pub user_id: Uuid,
    pub client_id: Uuid,
    pub scopes: Json<Vec<String>>,
    /// Where its one authorization code was sent, and the PKCE challenge that code answers to.
    pub redirect_uri: String,
    pub code_challenge: String,
    pub expires_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "client_id")]
    pub client: BelongsTo<OAuthClient>,
}

impl OAuthGrant {
    pub fn live() -> Condition {
        Self::revoked_at.is_null() & Self::expires_at.gt(laravel::now().timestamp())
    }
}

pub struct OAuthGrantPolicy;

#[policy]
impl OAuthGrantPolicy {
    pub fn delete(user: &User, grant: &OAuthGrant) -> Access {
        if user.id == grant.user_id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OAuthTokenKind {
    Code,
    Access,
    Refresh,
}

/// Only the digest is kept: the token itself is told once, to the app.
#[model(table = "oauth_tokens")]
pub struct OAuthToken {
    pub id: Uuid,
    pub grant_id: Uuid,
    pub kind: OAuthTokenKind,
    #[serde(skip)]
    pub digest: String,
    pub expires_at: Timestamp,
    pub used_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
