use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// ACCT-B03: a browser a member is signed in from, as the database session store keeps it.
#[model(table = "sessions")]
pub struct LoginSession {
    pub id: String,
    pub user_id: Option<Uuid>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    #[serde(skip)]
    pub payload: String,
    pub last_activity: Timestamp,
}
