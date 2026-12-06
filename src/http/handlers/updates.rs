use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions::updater::{self, InstallUpdate};
use crate::models::{UpdatePolicy, User};
use crate::support::locale::Locale;
use crate::support::updater::Command;

/// ADMIN-B56: what the updater last reported: the running release, a new one, or an update under way.
pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(UpdatePolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/Updates",
        props! {
            update => updater::status(),
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}

/// ADMIN-B57: Install now installs the release the administrator saw, never a newer one.
pub async fn store(user: Authenticated<User>, Valid(input): Valid<InstallUpdate>) -> laravel::Result<Redirect> {
    user.authorize(UpdatePolicy::create, ()).await?;

    updater::ask(&user, Command::Install { id: input.id }).await?;

    Ok(Redirect::back().with("status", "update-started"))
}
