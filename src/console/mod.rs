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

/// Restore a backup's database. Refuses until restore is rebuilt on `pg_restore`.
#[command("backup:restore")]
pub async fn restore_backup(console: &mut Console) -> laravel::Result<u8> {
    console.error(backups::UNAVAILABLE);

    // A refusal is a failure to the script that called this.
    Ok(1)
}
