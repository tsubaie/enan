use laravel::queue::{Queueable, job};

use crate::actions::trash;

/// ADMIN-B48: the nightly purge of the trash, and of old sign-in entries (ADMIN-B72).
#[derive(Queueable)]
pub struct PurgeTrash;

#[job]
impl PurgeTrash {
    pub async fn handle(self) -> laravel::Result<()> {
        trash::purge().await?;
        trash::prune_sign_ins().await?;

        Ok(())
    }
}
