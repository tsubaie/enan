use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// ADMIN-B65: the Google OAuth client an administrator saved. One row at most; its secret is
/// sealed with the application key and never leaves the server.
#[model(table = "google_settings")]
pub struct GoogleSettings {
    pub id: Uuid,
    pub client_id: String,
    #[serde(skip)]
    pub client_secret: Encrypted<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
