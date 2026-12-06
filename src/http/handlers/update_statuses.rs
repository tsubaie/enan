use laravel::prelude::*;

use crate::actions::updater;
use crate::models::{UpdatePolicy, User};
use crate::support::updater::Status;

/// ADMIN-B59: the updater's status alone, which the Updates page asks for while an update runs. It is
/// plain JSON, so a request that meets the app restarting fails quietly and is simply asked again.
pub async fn show(user: Authenticated<User>) -> laravel::Result<Json<Option<Status>>> {
    user.authorize(UpdatePolicy::view_any, ()).await?;

    Ok(Json(updater::status()))
}
