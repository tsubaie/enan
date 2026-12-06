use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::models::{User, UserPolicy};
use crate::support::locale::Locale;

/// ADMIN-B39: the admin command center — workspace telemetry, system health, and recent audit activity.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(UserPolicy::view_any, ()).await?;

    let overview = actions::admin::overview().await?;

    Ok(inertia::render(
        "admin/Overview",
        props! {
            members => overview.members,
            stats => overview.stats,
            backups_count => overview.backups_count,
            mail_ready => overview.mail_ready,
            last_backup => overview.last_backup,
            failed_jobs => overview.failed_jobs,
            active_jobs => overview.active_jobs,
            last_change => overview.last_change,
            messages => Locale::of(&request).messages(&["common", "admin", "errors", "tasks", "committees", "notes", "kpis"]),
        },
    ))
}
