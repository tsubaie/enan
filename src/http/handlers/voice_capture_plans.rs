use laravel::prelude::*;

use crate::actions::voice_captures::{self, VoiceCaptureView};
use crate::models::{User, VoiceCapture, VoiceCaptureMode};

#[laravel::input]
#[validate(authenticated)]
pub struct RedraftVoiceCapture {
    pub transcript: Option<String>,
    pub mode: Option<VoiceCaptureMode>,
    #[serde(default)]
    pub confirm_destination_change: bool,
}

/// VOICE-B08, VOICE-B09: re-plan proposals from the persisted or edited transcript without re-transcribing audio.
pub async fn store(
    user: Authenticated<User>,
    voice_capture: VoiceCapture,
    Valid(input): Valid<RedraftVoiceCapture>,
) -> laravel::Result<Json<VoiceCaptureView>> {
    let view = voice_captures::redraft(
        &user,
        &voice_capture,
        input.transcript,
        input.mode,
        input.confirm_destination_change,
    )
    .await?;

    Ok(Json(view))
}
