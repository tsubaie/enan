use laravel::queue::{Queueable, job};

use crate::actions::reminders;

/// KPIS-B30: the morning's reminders of KPIs with no reading for their period.
#[derive(Queueable)]
pub struct SendKpiReminders;

#[job(unique_for = 1.hours(), queue = "default", tries = 3, backoff = 1.minutes(), timeout = 2.minutes())]
impl SendKpiReminders {
    pub async fn handle(self) -> laravel::Result<()> {
        reminders::kpis().await
    }
}
