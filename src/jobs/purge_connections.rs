use laravel::queue::{Queueable, job};

use crate::actions::oauth;

/// MCP-B09: clears ended connections, spent tokens and apps nobody uses.
#[derive(Queueable)]
pub struct PurgeConnections;

#[job(unique_for = 1.hours(), queue = "default", tries = 3, backoff = 1.minutes(), timeout = 2.minutes())]
impl PurgeConnections {
    pub async fn handle(self) -> laravel::Result<()> {
        oauth::prune_idle().await
    }
}
