use laravel::auth::policy;
use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::User;

/// ADMIN-B24: the AI provider's key an administrator saved, apart from the settings registry. The
/// key is sealed with the application key and is never sent to a page.
#[model]
pub struct AiCredential {
    pub id: Uuid,
    pub provider: String,
    #[serde(skip)]
    pub api_key: Encrypted<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl AiCredential {
    /// ADMIN-B23: the only provider.
    pub const OPENROUTER: &str = "openrouter";
}

/// ADMIN-B24: members can neither read nor change the AI connection.
pub struct AiCredentialPolicy;

#[policy]
impl AiCredentialPolicy {
    pub fn view(user: &User) -> bool {
        user.is_admin()
    }

    pub fn update(user: &User) -> bool {
        user.is_admin()
    }
}
