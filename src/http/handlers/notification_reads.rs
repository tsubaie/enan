use laravel::prelude::*;

use crate::actions;
use crate::http::handlers::{kpis, notes, people, tasks};
use crate::models::{Notification, NotificationPolicy, NotificationSubject, User};

/// NOTIF-B05: opening a line reads it and goes to its record, in one request.
pub async fn store(user: Authenticated<User>, notification: Notification) -> laravel::Result<Redirect> {
    user.authorize(NotificationPolicy::read, &notification).await?;

    actions::notifications::mark_read(&notification).await?;

    let panel = notification.subject_id.to_string();

    Ok(match notification.subject_type {
        // The tasks list opens on a view that may not hold the task; All holds every open one.
        NotificationSubject::Task => redirect!(tasks::index).with_query([("view", "all"), ("panel", panel.as_str())]),
        NotificationSubject::Note => redirect!(notes::index).with_query([("panel", panel.as_str())]),
        NotificationSubject::Kpi => redirect!(kpis::index).with_query([("panel", panel.as_str())]),
        NotificationSubject::Person => redirect!(people::index).with_query([("panel", panel.as_str())]),
    })
}
