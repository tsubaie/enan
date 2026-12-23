use laravel::http::StatusCode;
use laravel::prelude::*;

use crate::actions::voice_captures::{self, VoiceCaptureView};
use crate::models::{User, VoiceCapture};

/// VOICE-B06, VOICE-B09: return private capture status, transcript, and proposals strictly to its recorder.
pub async fn show(user: Authenticated<User>, voice_capture: VoiceCapture) -> laravel::Result<Json<VoiceCaptureView>> {
    Ok(Json(voice_captures::show(&user, &voice_capture).await?))
}

/// VOICE-B05, VOICE-B09: delete a private voice capture and its private audio file.
pub async fn destroy(user: Authenticated<User>, voice_capture: VoiceCapture) -> laravel::Result<StatusCode> {
    voice_captures::destroy(&user, &voice_capture).await?;
    Ok(StatusCode::NO_CONTENT)
}
