use laravel::queue::{Queueable, job};

use crate::actions::assistant_calls;

/// ASST-C10: ends the voice calls whose browser closed, crashed or lost its connection, and saves their summaries.
#[derive(Queueable)]
pub struct EndAbandonedCalls;

#[job(unique_for = 10.minutes(), queue = "default", tries = 1, timeout = 5.minutes())]
impl EndAbandonedCalls {
    pub async fn handle(self) -> laravel::Result<()> {
        assistant_calls::end_abandoned().await
    }
}
