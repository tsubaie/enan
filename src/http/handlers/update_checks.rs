use laravel::prelude::*;

use crate::actions::updater;
use crate::models::{UpdatePolicy, User};
use crate::support::updater::Command;

/// ADMIN-B57: Check now asks the updater to look at the channel at once.
pub async fn store(user: Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(UpdatePolicy::create, ()).await?;

    updater::ask(&user, Command::Check).await?;

    Ok(Redirect::back().with("status", "update-check-started"))
}
