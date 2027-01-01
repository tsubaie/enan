use laravel::prelude::*;
use schemars::JsonSchema;
use serde::Serialize;

use super::notifications::NotificationFilters;
use crate::actions;
use crate::actions::notifications::Feed;
use crate::models::User;

/// What is left to read, for the app's badge.
#[derive(Serialize, JsonSchema)]
pub struct Unread {
    unread: u64,
}

/// MOBILE-B28: the member's own lines, the newest first.
pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<NotificationFilters>,
) -> laravel::Result<Json<Feed>> {
    Ok(Json(actions::notifications::feed(&user, filters.query()).await?))
}

pub async fn unread(user: &User) -> laravel::Result<Json<Unread>> {
    let viewer = user.viewer_scope().await?;

    Ok(Json(Unread {
        unread: actions::notifications::unread_count(user.id, viewer).await?,
    }))
}
