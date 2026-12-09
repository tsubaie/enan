use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::models::{JobPolicy, User};
use crate::support::locale::Locale;

/// ADMIN-B15: how many jobs the queue holds, what failed, and what completed.
pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(JobPolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/Jobs",
        props! {
            jobs => actions::jobs::list().await?,
            queue => actions::jobs::counts().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}
