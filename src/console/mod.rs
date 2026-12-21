use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::actions::{backups, oauth, reminders};
use crate::jobs::{CreateBackup, PurgeMcpState, PurgeNotifications, PurgeTrash, SendKpiReminders, SendTaskReminders};
use crate::services::updater::Updater;

// Times are UTC, as the framework's schedule is.
#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // ADMIN-B12: nightly workspace backup at 03:00 UTC.
    schedule.job(CreateBackup { requested_by: None }).daily_at("03:00");
    // ADMIN-B48: the trash purge, nightly at 03:30 UTC.
    schedule.job(PurgeTrash).daily_at("03:30");
    // NOTIF-B13: old notification lines, nightly at 03:15 UTC.
    schedule.job(PurgeNotifications).daily_at("03:15");
    // MCP-I03: prune expired OAuth tokens, codes, receipts, approvals, and unused DCR clients.
    schedule.job(PurgeMcpState).daily_at("03:45");
    // NOTIF-B18, KPIS-B30: reminders go out in the workspace's morning, so each hour asks whether it is.
    schedule.job(SendTaskReminders).hourly().when(reminders::is_due);
    schedule.job(SendKpiReminders).hourly().when(reminders::is_due);
}

/// Announce and install new images of the app (ADMIN-B56). Run by the `updater` service, which
/// alone is given the Docker socket.
#[command("updater:run")]
pub async fn run_updater(console: &mut Console) -> laravel::Result<u8> {
    console.info("Watching the app's channel for new images.");

    Updater::from_config().run().await?;

    Ok(0)
}

/// Write a backup now, as the nightly schedule does, and print its ID as JSON.
#[command("backup:create")]
pub async fn create_backup(console: &mut Console) -> laravel::Result<u8> {
    // ADMIN-B12: never alongside a backup that is already queued or running.
    if !backups::claim().await? {
        console.error("A backup is already in progress.");
        return Ok(1);
    }

    if let Err(error) = (CreateBackup { requested_by: None }).run().await {
        console.error(error.to_string());
        return Ok(1);
    }

    // The job audits the backup but does not say which one it wrote: the newest is it.
    match backups::list(&backups::dir()?).first() {
        Some(backup) => {
            console.line(serde_json::json!({ "id": backup.id }).to_string());
            Ok(0)
        }
        None => Ok(1),
    }
}

/// Restore a verified PostgreSQL backup by ID using `pg_restore`.
#[command("backup:restore")]
pub async fn restore_backup(
    /// The backup UUID to restore.
    id: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    match backups::restore_database(&backups::dir()?, &id).await {
        Ok(()) => {
            console.info(format!("Restored backup {id}."));
            Ok(0)
        }
        Err(error) => {
            console.error(error.to_string());
            Ok(1)
        }
    }
}

/// Invalidates all OAuth grants, codes, access/refresh tokens, pending logins, and MCP approvals
/// after a manual database restore.
#[command("mcp:invalidate-restored")]
pub async fn invalidate_restored_mcp(console: &mut Console) -> laravel::Result<u8> {
    oauth::invalidate_after_restore().await?;
    console.info("Invalidated all OAuth grants, tokens, codes, approvals, and cached authorization requests.");
    Ok(0)
}
