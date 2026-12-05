use std::path::PathBuf;

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::actions::backups::{self, Restored};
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
    /// Restore although the database looks open: its `-shm` file is left from a crash.
    #[arg(long)]
    force: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    // ADMIN-B13, ADMIN-B32: only a backup whose sizes and checksums agree with its manifest is restored.
    let restored = backups::restore(&backups::dir(), &id, &to, force)?;

    match restored {
        Restored::Done => console.success(format!(
            "Backup `{id}` restored to {}. The database it replaced is kept as {}.replaced.",
            to.display(),
            to.display()
        )),
        Restored::NotABackup => console.error(format!("`{id}` does not verify as a backup; nothing was changed.")),
        Restored::InUse => console.error(format!(
            "{} is open: stop the application first, or pass --force if it is not running. Nothing was changed.",
            to.display()
        )),
    }

    // A refusal is a failure to the script that called this.
    Ok(u8::from(restored != Restored::Done))
}
