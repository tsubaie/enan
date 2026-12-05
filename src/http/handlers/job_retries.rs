use laravel::prelude::*;

use crate::actions;
use crate::models::{JobPolicy, User};

/// ADMIN-B15: Retry queues a failed job again with the same payload.
pub async fn store(user: Authenticated<User>, Params(job): Params<String>) -> laravel::Result<Redirect> {
    user.authorize(JobPolicy::retry, ()).await?;

    if !actions::jobs::retry(&user, &job).await? {
        laravel::abort!(404);
    }

    Ok(Redirect::back())
}
