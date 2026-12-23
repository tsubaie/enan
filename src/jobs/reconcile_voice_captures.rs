use laravel::queue::{Queueable, job};

use crate::actions::voice_captures;

/// VOICE-B03: periodically recovers committed voice captures whose post-commit dispatch was missed.
#[derive(Queueable)]
pub struct ReconcileVoiceCaptures;

#[job(unique)]
impl ReconcileVoiceCaptures {
    pub async fn handle(self) -> laravel::Result<()> {
        let _ = voice_captures::reconcile_undispatched().await?;
        Ok(())
    }
}
