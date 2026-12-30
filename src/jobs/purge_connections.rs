use laravel::queue::{Queueable, job};

use crate::actions::{idempotency, mobile, oauth};

/// MCP-B09, MOBILE-B14, B20: clears ended connections, spent tokens, apps nobody uses, phones left unused
/// and the keys of old edits.
#[derive(Queueable)]
pub struct PurgeConnections;

#[job(unique_for = 1.hours(), queue = "default", tries = 3, backoff = 1.minutes(), timeout = 2.minutes())]
impl PurgeConnections {
    pub async fn handle(self) -> laravel::Result<()> {
        oauth::prune_idle().await?;
        mobile::prune_idle().await?;
        idempotency::prune().await
    }
}
