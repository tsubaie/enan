use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::actions::backups;
use crate::models::{User, UserPolicy};
use crate::support::locale::Locale;

/// ADMIN-B39: the overview reads what the administration pages already load and says first
/// whether anything needs the administrator.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(UserPolicy::view_any, ()).await?;

    let members = actions::users::list().await?;

    Ok(inertia::render(
        "admin/Overview",
        props! {
            members => serde_json::json!({
                "active": members.iter().filter(|member| member.is_active).count(),
                "admins": members
                    .iter()
                    .filter(|member| member.is_active && member.role == crate::models::Role::Admin)
                    .count(),
            }),
            ai => actions::ai::status().await?,
            last_backup => backups::rows(&backups::dir()).first().map(|backup| backup.created_at),
            failed_jobs => actions::jobs::failed_count().await?,
            active_jobs => crate::models::QueuedJob::query().count().await?,
            last_change => actions::audit::last_change().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}
