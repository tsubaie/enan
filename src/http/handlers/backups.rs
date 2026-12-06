use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions::backups;
use crate::models::{BackupPolicy, User};
use crate::support::locale::Locale;

/// ADMIN-B12: the backups and the restore notice.
pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(BackupPolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/Backups",
        props! {
            backups => backups::rows(&backups::dir()),
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}

/// ADMIN-B12: "Create backup" queues the backup; a worker writes it.
pub async fn store(user: Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(BackupPolicy::create, ()).await?;

    // shortcut: the job cannot write a backup on PostgreSQL yet, so the page says so; dispatch `CreateBackup` again with the rework.
    Ok(Redirect::back().with("status", "backup-unavailable"))
}

pub async fn destroy(user: Authenticated<User>, Params(backup): Params<String>) -> laravel::Result<Redirect> {
    user.authorize(BackupPolicy::delete, ()).await?;

    if !backups::delete(&user, &backups::dir(), &backup).await? {
        laravel::abort!(404);
    }

    Ok(Redirect::back())
}
