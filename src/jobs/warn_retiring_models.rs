use laravel::queue::{Queueable, job};

use crate::actions::ai_settings;

/// AI-B12: tells administrators when a selected model is about to stop working.
#[derive(Queueable)]
pub struct WarnRetiringModels;

#[job(unique_for = 1.hours(), queue = "default", tries = 3, backoff = 1.minutes(), timeout = 2.minutes())]
impl WarnRetiringModels {
    pub async fn handle(self) -> laravel::Result<()> {
        ai_settings::warn_retiring_models().await
    }
}
