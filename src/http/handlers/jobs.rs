use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::models::{JobPolicy, User};
use crate::support::locale::Locale;

/// ADMIN-B15: what the queue holds and what failed.
pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(JobPolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/Jobs",
        props! {
            jobs => actions::jobs::list().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}

/// ADMIN-B15: Cancel takes a waiting job off the queue.
pub async fn destroy(user: Authenticated<User>, Params(job): Params<i64>) -> laravel::Result<Redirect> {
    user.authorize(JobPolicy::cancel, ()).await?;

    if !actions::jobs::cancel(&user, job).await? {
        laravel::abort!(404);
    }

    Ok(Redirect::back())
}
