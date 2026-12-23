use laravel::queue::{Queueable, job};

use crate::actions::voice_captures;

/// VOICE-B05, VOICE-B06, VOICE-B07: nightly private audio/transcript/proposal retention cleanup.
/// Runs regardless of whether `ai.enabled` is currently true.
#[derive(Queueable)]
pub struct PurgeVoiceData;

#[job(unique)]
impl PurgeVoiceData {
    pub async fn handle(self) -> laravel::Result<()> {
        let _ = voice_captures::purge_expired().await?;
        Ok(())
    }
}
