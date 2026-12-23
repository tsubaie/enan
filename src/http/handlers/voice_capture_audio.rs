use laravel::prelude::*;

use crate::actions::voice_captures;
use crate::models::{User, VoiceCapture};

/// VOICE-B05, VOICE-B06: stream private audio only to its recorder while retained and unexpired.
pub async fn show(user: Authenticated<User>, voice_capture: VoiceCapture) -> laravel::Result<Response> {
    let response = voice_captures::audio(&user, &voice_capture).await?;

    Ok(response
        .with_header("cache-control", "private, no-store")
        .into_response())
}
