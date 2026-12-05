use laravel::auth::policy;
use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::User;

/// ADMIN-B60: the outgoing mail server an administrator saved. One row at most; its password is
/// sealed with the application key and never leaves the server.
#[model(table = "mail_settings")]
pub struct MailSettings {
    pub id: Uuid,
    pub host: String,
    pub port: i64,
    #[default]
    pub username: String,
    #[serde(skip)]
    pub password: Option<Encrypted<String>>,
    pub from_address: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// ADMIN-B60: administrators only.
pub struct MailSettingsPolicy;

#[policy]
impl MailSettingsPolicy {
    pub fn view(user: &User) -> bool {
        user.is_admin()
    }

    pub fn update(user: &User) -> bool {
        user.is_admin()
    }
}
