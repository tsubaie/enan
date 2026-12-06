use laravel::prelude::*;

use crate::actions;
use crate::models::{Notification, NotificationPolicy, User};

/// NOTIF-B05: opening a line reads it and goes to its record, in one request.
pub async fn store(user: Authenticated<User>, notification: Notification) -> laravel::Result<Redirect> {
    user.authorize(NotificationPolicy::read, &notification).await?;

    actions::notifications::mark_read(&notification).await?;

    Ok(Redirect::to(notification.subject_type.href(notification.subject_id)))
}
