use laravel::queue::{Queueable, job};

use crate::ai::budget;

/// AI-B04: holds as uncertain the spending of streamed AI calls that a crash or a restart left open.
#[derive(Queueable)]
pub struct SettleAbandonedAiRuns;

#[job(unique_for = 1.hours(), queue = "default", tries = 3, backoff = 1.minutes(), timeout = 2.minutes())]
impl SettleAbandonedAiRuns {
    pub async fn handle(self) -> laravel::Result<()> {
        budget::settle_abandoned().await
    }
}
