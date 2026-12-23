use laravel::prelude::*;

use crate::actions::voice_captures::{self, VoiceCaptureView};
use crate::models::{User, VoiceCapture};

#[laravel::input]
#[validate(authenticated)]
pub struct RetryVoiceCapture {
    #[serde(default)]
    pub confirm_destination_change: bool,
}

/// AI-B03, VOICE-B04: manually retry transcription for a failed or cancelled capture.
pub async fn store(
    user: Authenticated<User>,
    voice_capture: VoiceCapture,
    Valid(input): Valid<RetryVoiceCapture>,
) -> laravel::Result<Json<VoiceCaptureView>> {
    let view = voice_captures::retry(&user, &voice_capture, input.confirm_destination_change).await?;

    Ok(Json(view))
}
