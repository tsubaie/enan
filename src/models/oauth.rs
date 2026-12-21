use laravel::auth::policy;
use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OAuthClientType {
    Hosted,
    Native,
}

#[model(table = "oauth_clients")]
pub struct OAuthClient {
    pub id: Uuid,
    pub client_id: String,
    pub client_name: String,
    pub client_type: OAuthClientType,
    pub redirect_uris: Json<Vec<String>>,
    pub grant_types: Json<Vec<String>>,
    pub response_types: Json<Vec<String>>,
    #[default]
    pub token_endpoint_auth_method: String,
    pub requested_scope: Option<String>,
    pub last_used_at: Option<Timestamp>,
    pub disabled_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "oauth_grants")]
pub struct OAuthGrant {
    pub id: Uuid,
    pub user_id: Uuid,
    pub client_id: Uuid,
    pub resource: String,
    pub scopes: Json<Vec<String>>,
    pub selected_domains: Json<Vec<String>>,
    pub consented_at: Timestamp,
    pub expires_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "user_id")]
    pub user: BelongsTo<User>,
    #[belongs_to(foreign_key = "client_id")]
    pub client: BelongsTo<OAuthClient>,
}

pub struct OAuthGrantPolicy;

#[policy]
impl OAuthGrantPolicy {
    pub fn view(user: &User, grant: &OAuthGrant) -> bool {
        user.id == grant.user_id
    }

    pub fn revoke(user: &User, grant: &OAuthGrant) -> bool {
        user.id == grant.user_id
    }
}

#[model(table = "oauth_authorization_codes")]
pub struct OAuthAuthorizationCode {
    pub id: Uuid,
    #[serde(skip)]
    pub code_digest: String,
    pub grant_id: Uuid,
    pub redirect_uri: String,
    #[serde(skip)]
    pub code_challenge: String,
    pub issued_at: Timestamp,
    pub expires_at: Timestamp,
    pub consumed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "oauth_access_tokens")]
pub struct OAuthAccessToken {
    pub id: Uuid,
    #[serde(skip)]
    pub token_digest: String,
    pub grant_id: Uuid,
    pub family_id: Uuid,
    pub scopes: Json<Vec<String>>,
    pub issued_at: Timestamp,
    pub expires_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table = "oauth_refresh_tokens")]
pub struct OAuthRefreshToken {
    pub id: Uuid,
    #[serde(skip)]
    pub token_digest: String,
    pub grant_id: Uuid,
    pub family_id: Uuid,
    pub parent_id: Option<Uuid>,
    pub replaced_by_id: Option<Uuid>,
    pub scopes: Json<Vec<String>>,
    pub issued_at: Timestamp,
    pub expires_at: Timestamp,
    pub consumed_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum McpReceiptState {
    InFlight,
    Committed,
    OutcomeUnknown,
}

#[model(table = "mcp_write_receipts")]
pub struct McpWriteReceipt {
    pub id: Uuid,
    pub grant_id: Uuid,
    pub tool: String,
    pub request_id: Uuid,
    pub args_digest: String,
    pub state: McpReceiptState,
    pub outcome: Option<Value>,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum McpApprovalState {
    Pending,
    Approved,
    Denied,
    Consumed,
}

#[model(table = "mcp_approvals")]
pub struct McpApproval {
    pub id: Uuid,
    pub approval_token: String,
    pub grant_id: Uuid,
    pub tool: String,
    pub request_id: Uuid,
    pub actor_id: Uuid,
    pub client_id: Uuid,
    pub args_digest: String,
    pub affected_versions: Value,
    #[serde(skip)]
    pub review_payload: Option<String>,
    pub state: McpApprovalState,
    pub expires_at: Timestamp,
    pub decided_at: Option<Timestamp>,
    pub consumed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(OAuthClient)]
pub struct OAuthClientFactory;

impl OAuthClientFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<OAuthClient> {
        create!(OAuthClient {
            client_id: format!("enan_cli_{}", laravel::str::uuid7().simple()),
            client_name: fake.company(),
            client_type: OAuthClientType::Hosted,
            redirect_uris: Json(vec![crate::config::mcp::DEFAULT_HOSTED_CALLBACK.to_owned()]),
            grant_types: Json(vec!["authorization_code".to_owned(), "refresh_token".to_owned()]),
            response_types: Json(vec!["code".to_owned()]),
            token_endpoint_auth_method: "none",
        })
    }
}
