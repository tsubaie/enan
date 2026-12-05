use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::actions::backups;
use crate::jobs::CreateBackup;
use crate::models::{BackupPolicy, User};
use crate::support::locale::Locale;

/// ADMIN-B12: the backups, the retention and the restore notice.
pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(BackupPolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/Backups",
        props! {
            backups => backups::rows(&backups::dir()),
            retention => actions::settings::whole("retention.backup_count").await?,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}

/// ADMIN-B12: "Create backup" queues the backup; a worker writes it.
pub async fn store(user: Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(BackupPolicy::create, ()).await?;

    CreateBackup {
        requested_by: Some(user.id),
    }
    .dispatch()
    .await?;

    Ok(Redirect::back().with("status", "backup-started"))
}

pub async fn destroy(user: Authenticated<User>, Params(backup): Params<String>) -> laravel::Result<Redirect> {
    user.authorize(BackupPolicy::delete, ()).await?;

    if !backups::delete(&user, &backups::dir(), &backup).await? {
        laravel::abort!(404);
    }

    Ok(Redirect::back())
}
