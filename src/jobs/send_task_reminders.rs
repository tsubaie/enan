use laravel::queue::{Queueable, job};

use crate::actions::reminders;

/// NOTIF-B18, B19: the morning's reminders of tasks due today and tasks now late.
#[derive(Queueable)]
pub struct SendTaskReminders;

#[job(unique_for = 1.hours(), queue = "default", tries = 3, backoff = 1.minutes(), timeout = 2.minutes())]
impl SendTaskReminders {
    pub async fn handle(self) -> laravel::Result<()> {
        reminders::tasks().await
    }
}
