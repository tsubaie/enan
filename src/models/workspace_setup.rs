use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// ADMIN-B01: the one row that says whether the workspace was set up, and holds the hash of the
/// setup token until the replay window closes.
#[model(table = "workspace_setup")]
pub struct WorkspaceSetup {
    pub id: Uuid,
    #[serde(skip)]
    pub token_hash: Option<String>,
    pub completed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// ADMIN-B02: a recovery token that was used, by its hash, so it is refused from then on.
#[model]
pub struct RecoveryToken {
    pub id: Uuid,
    #[serde(skip)]
    pub token_hash: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
