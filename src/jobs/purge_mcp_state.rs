use laravel::queue::{Queueable, job};

use crate::actions::oauth;

/// Prunes expired OAuth authorization codes, access tokens, expired refresh token families,
/// write idempotency receipts, expired approvals, and unused DCR clients.
#[derive(Queueable)]
pub struct PurgeMcpState;

#[job]
impl PurgeMcpState {
    pub async fn handle(self) -> laravel::Result<()> {
        oauth::prune_expired().await
    }
}
