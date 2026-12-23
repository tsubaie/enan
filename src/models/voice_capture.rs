use laravel::auth::{Access, policy};
use laravel::db::Json;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

/// Capture intent selected by the recorder (`VOICE-B01`, `VOICE-B08`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VoiceCaptureMode {
    #[default]
    Auto,
    Task,
    Note,
    Meeting,
    Transcript,
}

/// Resumable upload session state (`VOICE-B02`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VoiceUploadStatus {
    #[default]
    Open,
    Committed,
    Abandoned,
    Expired,
}

/// Lifecycle state of a private voice capture (`VOICE-B03`–`VOICE-B07`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum VoiceCaptureStatus {
    PendingTranscription,
    Transcribing,
    Transcribed,
    Planning,
    Ready,
    PartiallyReviewed,
    Completed,
    Failed,
    Expired,
    Cancelled,
}

/// Metadata for one verified chunk uploaded to a resumable `voice_uploads` session (`VOICE-B02`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceChunkMeta {
    pub seq: u32,
    pub byte_len: u64,
    pub sha256: String,
}

/// One timestamped (and optionally speaker-labeled) transcript segment (`VOICE-B03`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub speaker: Option<String>,
    pub start_seconds: f64,
    pub end_seconds: f64,
    pub text: String,
}

/// Resumable chunked voice upload session bound to its owner (`VOICE-B02`).
#[model(table = "voice_uploads")]
pub struct VoiceUpload {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub idempotency_key: Option<String>,
    #[default]
    pub mode: VoiceCaptureMode,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    pub declared_mime: String,
    pub filename: Option<String>,
    pub expected_bytes: Option<i64>,
    pub duration_seconds: Option<i32>,
    pub captured_at: Option<Timestamp>,
    #[default]
    pub captured_at_uncertain: bool,
    #[default]
    pub diarize: bool,
    #[default]
    pub received_chunks: Json<Vec<VoiceChunkMeta>>,
    #[default]
    pub total_bytes: i64,
    #[default]
    pub status: VoiceUploadStatus,
    pub capture_id: Option<Uuid>,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl VoiceUpload {
    pub fn is_expired(&self, now: Timestamp) -> bool {
        self.expires_at <= now
    }
}

pub struct VoiceUploadPolicy;

#[policy]
impl VoiceUploadPolicy {
    pub fn view(user: &User, upload: &VoiceUpload) -> Access {
        if upload.owner_id == user.id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn update(user: &User, upload: &VoiceUpload) -> Access {
        Self::view(user, upload)
    }
}

/// Private voice recording and its persisted transcript (`VOICE-B03`–`VOICE-B07`).
/// Strictly restricted to `owner_id`; sharing any derived note never exposes this record.
#[model(table = "voice_captures")]
pub struct VoiceCapture {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub upload_id: Option<Uuid>,
    #[default]
    pub mode: VoiceCaptureMode,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    pub status: VoiceCaptureStatus,
    #[default]
    pub attempt_generation: i32,
    pub active_run_id: Option<Uuid>,
    pub audio_path: Option<String>,
    pub audio_mime: String,
    pub audio_bytes: i64,
    pub audio_sha256: String,
    #[default]
    pub duration_seconds: i32,
    pub captured_at: Timestamp,
    #[default]
    pub captured_at_uncertain: bool,
    #[default]
    pub diarize: bool,
    pub approved_destination_label: Option<String>,
    #[default]
    pub approved_destination_local: bool,
    pub transcript: Option<String>,
    pub transcript_segments: Option<Json<Vec<TranscriptSegment>>>,
    pub language_detected: Option<String>,
    pub error_code: Option<String>,
    pub transcribed_at: Option<Timestamp>,
    pub dispatched_at: Option<Timestamp>,
    pub audio_expires_at: Option<Timestamp>,
    pub audio_deleted_at: Option<Timestamp>,
    pub transcript_expires_at: Option<Timestamp>,
    pub review_completed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl VoiceCapture {
    pub fn has_live_audio(&self, now: Timestamp) -> bool {
        self.audio_path.is_some() && self.audio_deleted_at.is_none() && self.audio_expires_at.is_none_or(|at| at > now)
    }

    pub fn is_transcript_expired(&self, now: Timestamp) -> bool {
        self.status == VoiceCaptureStatus::Expired || self.transcript_expires_at.is_some_and(|at| at <= now)
    }
}

pub struct VoiceCapturePolicy;

#[policy]
impl VoiceCapturePolicy {
    pub fn view(user: &User, capture: &VoiceCapture) -> Access {
        if capture.owner_id == user.id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn update(user: &User, capture: &VoiceCapture) -> Access {
        Self::view(user, capture)
    }
}

#[factory(VoiceCapture)]
pub struct VoiceCaptureFactory;

impl VoiceCaptureFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<VoiceCapture> {
        let now: Timestamp = laravel::now().into();
        create!(VoiceCapture {
            owner_id: laravel::str::uuid7(),
            status: VoiceCaptureStatus::PendingTranscription,
            audio_mime: "audio/webm".to_owned(),
            audio_bytes: 1024,
            audio_sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_owned(),
            captured_at: now,
        })
    }

    pub fn transcribed(self, text: &'static str) -> Self {
        self.state(move |capture, _| {
            let now: Timestamp = laravel::now().into();
            capture
                .status(VoiceCaptureStatus::Transcribed)
                .transcript(text)
                .transcribed_at(now)
        })
    }
}
