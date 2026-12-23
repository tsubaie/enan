use laravel::prelude::*;

use crate::actions::voice_captures::{self, VoiceCaptureView};
use crate::models::{User, VoiceCapture};

/// VOICE-B06: return private capture status and transcript strictly to its recorder.
pub async fn show(user: Authenticated<User>, voice_capture: VoiceCapture) -> laravel::Result<Json<VoiceCaptureView>> {
    Ok(Json(voice_captures::show(&user, &voice_capture).await?))
}
