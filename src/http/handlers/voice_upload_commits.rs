use laravel::prelude::*;
use laravel::time::Timestamp;

use crate::actions::voice_captures::VoiceCaptureView;
use crate::actions::voice_uploads::{self, CommitUploadInput};
use crate::models::{User, VoiceUpload};

#[laravel::input]
#[validate(authenticated)]
pub struct CommitVoiceUpload {
    #[validate(required)]
    pub expected_chunks: u32,
    #[validate(required, max_length(64))]
    pub sha256: String,
    pub duration_seconds: Option<i32>,
    pub captured_at: Option<Timestamp>,
    pub captured_at_uncertain: Option<bool>,
}

/// VOICE-B02, VOICE-B03: verify assembled recording and commit once to trigger private transcription.
pub async fn store(
    user: Authenticated<User>,
    voice_upload: VoiceUpload,
    Valid(input): Valid<CommitVoiceUpload>,
) -> laravel::Result<Json<VoiceCaptureView>> {
    let view = voice_uploads::commit(
        &user,
        &voice_upload,
        CommitUploadInput {
            expected_chunks: input.expected_chunks,
            sha256: input.sha256,
            duration_seconds: input.duration_seconds,
            captured_at: input.captured_at,
            captured_at_uncertain: input.captured_at_uncertain,
        },
    )
    .await?;

    Ok(Json(view))
}
