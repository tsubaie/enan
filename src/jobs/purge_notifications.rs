use laravel::queue::{Queueable, job};

use crate::actions::notifications;

/// NOTIF-B13: the nightly purge of lines kept long enough.
#[derive(Queueable)]
pub struct PurgeNotifications;

#[job(queue = "default", tries = 3, backoff = 1.minutes(), timeout = 2.minutes())]
impl PurgeNotifications {
    pub async fn handle(self) -> laravel::Result<()> {
        notifications::purge_expired().await?;

        Ok(())
    }
}
