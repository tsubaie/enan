use laravel::prelude::*;

use super::api_notifications::{Unread, unread};
use crate::actions::{self, idempotency};
use crate::models::{Notification, NotificationPolicy, User};

/// MOBILE-B29.
pub async fn store(
    user: Authenticated<User>,
    notification: Notification,
    request: Request,
) -> laravel::Result<Json<Unread>> {
    user.authorize(NotificationPolicy::read, &notification).await?;

    idempotency::once(&user, &request, notification.id, async || {
        actions::notifications::mark_read(&user, &notification).await
    })
    .await?;

    unread(&user).await
}
