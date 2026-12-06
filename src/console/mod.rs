use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::actions::{backups, reminders};
use crate::jobs::{CreateBackup, PurgeNotifications, PurgeTrash, SendKpiReminders, SendTaskReminders};

// Times are UTC, as the framework's schedule is.
#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // ADMIN-B12: nightly workspace backup at 03:00 UTC.
    schedule.job(CreateBackup { requested_by: None }).daily_at("03:00");
    // ADMIN-B48: the trash purge, nightly at 03:30 UTC.
    schedule.job(PurgeTrash).daily_at("03:30");
    // NOTIF-B13: old notification lines, nightly at 03:15 UTC.
    schedule.job(PurgeNotifications).daily_at("03:15");
    // NOTIF-B18, KPIS-B30: reminders go out in the workspace's morning, so each hour asks whether it is.
    schedule.job(SendTaskReminders).hourly().when(reminders::is_due);
    schedule.job(SendKpiReminders).hourly().when(reminders::is_due);
}

/// Restore a verified PostgreSQL backup by ID using `pg_restore`.
#[command("backup:restore")]
pub async fn restore_backup(
    /// The backup UUID to restore.
    id: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    match backups::restore_database(&backups::dir(), &id).await {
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
