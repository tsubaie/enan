use laravel::queue::{Queueable, job};
use laravel::str::Uuid;
use serde_json::json;

use crate::actions::{audit, backups};
use crate::models::{AuditEntry, User};

/// ADMIN-B12: writes a backup: nightly by the schedule, or now for the administrator who asked.
#[derive(Queueable)]
pub struct CreateBackup {
    pub requested_by: Option<Uuid>,
}

#[job]
impl CreateBackup {
    pub async fn handle(self) -> laravel::Result<()> {
        let backup = backups::create(&backups::dir()).await?;
        let actor = match self.requested_by {
            Some(id) => User::find(id).await?,
            None => None,
        };

        audit::record_change(
            actor.as_ref(),
            "backup.created",
            AuditEntry::WORKSPACE,
            json!({ "id": backup.id }),
        )
        .await
    }
}
