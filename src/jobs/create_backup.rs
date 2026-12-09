use std::time::Instant;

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
        backups::claim().await?;
        let written = self.write().await;

        written.and(backups::finished().await)
    }

    async fn write(&self) -> laravel::Result<()> {
        let started = Instant::now();
        let backup = backups::create(&backups::dir()).await?;
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let bytes: u64 = backup.files.values().map(|file| file.bytes).sum();
        let actor = match self.requested_by {
            Some(id) => User::find(id).await?,
            None => None,
        };

        audit::record_change(
            actor.as_ref(),
            "backup.created",
            AuditEntry::WORKSPACE,
            json!({
                "id": backup.id,
                "bytes": bytes,
                "duration_ms": duration_ms,
                "trigger": if self.requested_by.is_some() { "manual" } else { "scheduled" },
            }),
        )
        .await
    }
}
