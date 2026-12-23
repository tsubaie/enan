use laravel::prelude::*;

use crate::actions::voice_uploads::{self, VoiceUploadLimits};
use crate::models::User;

/// VOICE-B01, VOICE-B02: advertise voice capture caps, accepted formats, and speech destination.
pub async fn show(user: Authenticated<User>) -> laravel::Result<Json<VoiceUploadLimits>> {
    Ok(Json(voice_uploads::limits(&user).await?))
}
