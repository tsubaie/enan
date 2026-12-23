use laravel::http::StatusCode;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::actions::voice_uploads::{self, OpenUploadInput, VoiceUploadState};
use crate::models::{User, VoiceCaptureMode, VoiceUpload};

#[laravel::input]
#[validate(authenticated)]
pub struct OpenVoiceUpload {
    #[validate(max_length(128))]
    pub idempotency_key: Option<String>,
    pub mode: Option<VoiceCaptureMode>,
    #[validate(required, max_length(128))]
    pub declared_mime: String,
    #[validate(max_length(255))]
    pub filename: Option<String>,
    pub expected_bytes: Option<i64>,
    pub duration_seconds: Option<i32>,
    pub captured_at: Option<Timestamp>,
    #[serde(default)]
    pub captured_at_uncertain: bool,
    #[serde(default)]
    pub diarize: bool,
    #[validate(max_length(64))]
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
}

/// VOICE-B02: open (or idempotently resume) a resumable chunked upload session bound to the caller.
pub async fn store(
    user: Authenticated<User>,
    Valid(input): Valid<OpenVoiceUpload>,
) -> laravel::Result<Json<VoiceUploadState>> {
    let state = voice_uploads::open(
        &user,
        OpenUploadInput {
            idempotency_key: input.idempotency_key,
            mode: input.mode.unwrap_or_default(),
            declared_mime: input.declared_mime,
            filename: input.filename,
            expected_bytes: input.expected_bytes,
            duration_seconds: input.duration_seconds,
            captured_at: input.captured_at,
            captured_at_uncertain: input.captured_at_uncertain,
            diarize: input.diarize,
            target_type: input.target_type,
            target_id: input.target_id,
        },
    )
    .await?;

    Ok(Json(state))
}

/// VOICE-B02: report received sequences so an interrupted client resumes cleanly.
pub async fn show(user: Authenticated<User>, voice_upload: VoiceUpload) -> laravel::Result<Json<VoiceUploadState>> {
    let state = voice_uploads::status(&user, &voice_upload).await?;

    Ok(Json(state))
}

/// VOICE-B02: abandon an open upload session and purge any staged chunks.
pub async fn destroy(user: Authenticated<User>, voice_upload: VoiceUpload) -> laravel::Result<StatusCode> {
    voice_uploads::abandon(&user, &voice_upload).await?;

    Ok(StatusCode::NO_CONTENT)
}
