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

/// ADMIN-B12: one backup at a time, by the claim. The job's lock only stops a second copy of the same
/// kind: a waiting nightly run must not refuse the one an administrator asks for.
#[job(unique_for = 1.hours())]
impl CreateBackup {
    fn unique_id(&self) -> &'static str {
        match self.requested_by {
            Some(_) => "manual",
            None => "nightly",
        }
    }

    pub async fn handle(self) -> laravel::Result<()> {
        // "Create backup" claims the run before it queues the job. The nightly run claims its own
        // and stands aside while another backup holds the claim.
        if self.requested_by.is_none() && !backups::claim().await? {
            return Ok(());
        }

        self.run().await
    }

    /// Writes the backup for a run already claimed, and releases the claim even when it fails.
    pub async fn run(self) -> laravel::Result<()> {
        let written = self.write().await;

        written.and(backups::finished().await)
    }

    async fn write(&self) -> laravel::Result<()> {
        let started = Instant::now();
        let backup = backups::create(&backups::dir()?).await?;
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
