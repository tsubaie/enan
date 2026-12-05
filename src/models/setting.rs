use laravel::auth::policy;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::User;

/// ADMIN-B07: one saved setting. A key with no row reads as its default from the registry.
#[model]
pub struct Setting {
    pub id: Uuid,
    pub key: String,
    /// `workspace`, or the id of the member whose preference this is (ACCT-B04).
    #[default]
    pub owner: String,
    pub value: serde_json::Value,
    pub updated_by: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Setting {
    pub const WORKSPACE: &str = "workspace";
}

/// ADMIN-B07: workspace settings are an administrator's; a member's own preferences are theirs (ACCT-B04).
pub struct SettingPolicy;

#[policy]
impl SettingPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin()
    }

    pub fn update(user: &User) -> bool {
        user.is_admin()
    }
}
