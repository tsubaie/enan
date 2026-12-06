use std::path::PathBuf;

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::actions::backups;
use crate::jobs::PurgeTrash;

// Times are UTC, as the framework's schedule is.
#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // shortcut: ADMIN-B12's nightly backup is off until backups are rebuilt on `pg_dump`; restore this line then.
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
    // shortcut: restore copied a SQLite file; it refuses until it is rebuilt on `pg_restore`.
    let _ = (id, to, force);
    console.error(backups::UNAVAILABLE);

    Ok(1)
}
