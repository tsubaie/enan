use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions::backups;
use crate::jobs::CreateBackup;
use crate::models::{BackupPolicy, User};
use crate::support::locale::Locale;

/// ADMIN-B12: the backups and the restore notice.
pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(BackupPolicy::view_any, ()).await?;

    let in_progress = backups::in_progress().await?;
    let rows = backups::rows(&backups::dir()?);

    Ok(inertia::render(
        "admin/Backups",
        props! {
            backups => rows,
            in_progress => in_progress,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}

/// ADMIN-B12: "Create backup" queues the backup; a worker writes it.
pub async fn store(user: Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(BackupPolicy::create, ()).await?;

    if backups::claim().await? {
        let queued = laravel::queue::dispatch(CreateBackup {
            requested_by: Some(user.id),
        })
        .await;
        // A nightly run that is still waiting holds the job's lock and has yet to claim: nothing was
        // queued here, so the claim is left for it...
        if !matches!(queued, Ok(Some(_))) {
            backups::finished().await?;
        }
        queued?;
    }

    inertia::flash("status", "backup-started")?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, Params(backup): Params<String>) -> laravel::Result<Redirect> {
    user.authorize(BackupPolicy::delete, ()).await?;

    if !backups::delete(&user, &backups::dir()?, &backup).await? {
        laravel::abort!(404);
    }

    Ok(Redirect::back())
}
