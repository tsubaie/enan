use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// MOBILE-B09: what the phone's browser hands to the app, which exchanges it for a token. Only the digest is kept.
#[model(table = "app_sign_in_codes")]
pub struct AppSignInCode {
    pub id: Uuid,
    pub user_id: Uuid,
    #[serde(skip)]
    pub digest: String,
    pub code_challenge: String,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// MOBILE-B20: an edit a phone made. The digest is of the whole request, so one key never stands for two edits.
#[model(table = "idempotency_keys")]
pub struct IdempotencyKey {
    pub id: Uuid,
    pub user_id: Uuid,
    pub key: Uuid,
    pub digest: String,
    pub record_id: Uuid,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
