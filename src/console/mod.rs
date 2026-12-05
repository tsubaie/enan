use std::path::PathBuf;

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::actions::backups;
use crate::jobs::{CreateBackup, PurgeTrash};

// Times are UTC, as the framework's schedule is.
#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // ADMIN-B12: a backup every night.
    schedule.job(CreateBackup { requested_by: None }).daily_at("02:30");
    // ADMIN-B48: the trash purge, nightly at 03:30 UTC.
    schedule.job(PurgeTrash).daily_at("03:30");
}

/// Restore a backup's database over a database file. Stop the application first.
#[command("backup:restore")]
pub async fn restore_backup(
    /// The id of the backup, as the Backups page lists it.
    id: String,
    /// The database file to replace, such as storage/app/database.sqlite.
    #[arg(long)]
    to: PathBuf,
    console: &mut Console,
) -> laravel::Result<()> {
    // ADMIN-B13, ADMIN-B32: only a backup whose sizes and checksums agree with its manifest is restored.
    if backups::restore(&backups::dir(), &id, &to)? {
        console.success(format!("Backup `{id}` restored to {}.", to.display()));
    } else {
        console.error(format!("`{id}` does not verify as a backup; nothing was changed."));
    }

    Ok(())
}
