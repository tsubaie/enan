use laravel::auth::Authorizable;
use laravel::db::{self, Json};
use laravel::model::create;
use laravel::prelude::*;
use laravel::storage;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::actions::voice_captures::{self, VoiceCaptureView};
use crate::ai::providers;
use crate::config::filesystems::VOICE_DISK;
use crate::jobs::TranscribeVoiceCapture;
use crate::models::{
    AiModality, Committee, CommitteePolicy, Note, NotePolicy, User, VoiceCapture, VoiceCaptureMode, VoiceCaptureStatus,
    VoiceChunkMeta, VoiceUpload, VoiceUploadPolicy, VoiceUploadStatus,
};
use crate::support::digest::sha256;

/// Server hard cap: 25 MiB (`VOICE-B02`).
pub const MAX_VOICE_BYTES: u64 = 25 * 1024 * 1024;
/// Maximum chunks accepted per upload session (prevents tiny-chunk inode/JSONB flooding).
pub const MAX_VOICE_CHUNKS: u32 = 512;
/// Client auto-stop threshold: 24 MiB (`VOICE-B01`).
pub const CLIENT_STOP_BYTES: u64 = 24 * 1024 * 1024;
/// Server hard duration cap: 900 seconds / 15 minutes (`VOICE-B02`).
pub const MAX_DURATION_SECONDS: i32 = 900;
/// Client auto-stop duration: 899 seconds (`VOICE-B01`).
pub const CLIENT_STOP_DURATION_SECONDS: i32 = 899;
/// Client chunk interval in seconds (ADR 0088).
pub const CHUNK_SECONDS: u32 = 5;
/// Idle partial uploads expire after 24 hours (`VOICE-B01`, `VOICE-B02`).
pub const UPLOAD_EXPIRY_HOURS: i64 = 24;

pub const ACCEPTED_MIMES: &[&str] = &[
    "audio/webm",
    "audio/mp4",
    "audio/x-m4a",
    "audio/m4a",
    "audio/mpeg",
    "audio/wav",
    "audio/x-wav",
    "audio/ogg",
    "audio/flac",
];

#[derive(Debug, Serialize)]
pub struct VoiceUploadLimits {
    pub max_bytes: u64,
    pub client_stop_bytes: u64,
    pub max_duration_seconds: i32,
    pub client_stop_duration_seconds: i32,
    pub chunk_seconds: u32,
    pub accepted_mimes: &'static [&'static str],
    pub speech_configured: bool,
    pub destination_label: Option<String>,
    pub destination_local: bool,
}

#[derive(Debug, Serialize)]
pub struct VoiceUploadState {
    pub upload_id: Uuid,
    pub status: VoiceUploadStatus,
    pub received_sequences: Vec<u32>,
    pub total_bytes: i64,
    pub capture_id: Option<Uuid>,
    pub expires_at: Timestamp,
}

impl From<&VoiceUpload> for VoiceUploadState {
    fn from(upload: &VoiceUpload) -> Self {
        let mut received_sequences: Vec<u32> = upload.received_chunks.0.iter().map(|chunk| chunk.seq).collect();
        received_sequences.sort_unstable();
        Self {
            upload_id: upload.id,
            status: upload.status,
            received_sequences,
            total_bytes: upload.total_bytes,
            capture_id: upload.capture_id,
            expires_at: upload.expires_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct OpenUploadInput {
    pub idempotency_key: Option<String>,
    pub mode: VoiceCaptureMode,
    pub declared_mime: String,
    pub filename: Option<String>,
    pub expected_bytes: Option<i64>,
    pub duration_seconds: Option<i32>,
    pub captured_at: Option<Timestamp>,
    pub captured_at_uncertain: bool,
    pub diarize: bool,
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CommitUploadInput {
    pub expected_chunks: u32,
    pub sha256: String,
    pub duration_seconds: Option<i32>,
    pub captured_at: Option<Timestamp>,
    pub captured_at_uncertain: Option<bool>,
}

/// VOICE-B01, VOICE-B02: advertise server limits, accepted formats, and active speech destination.
pub async fn limits(user: &User) -> laravel::Result<VoiceUploadLimits> {
    let planned = providers::plan_attempts(AiModality::Speech, Some(user), None).await?;
    let (speech_configured, destination_label, destination_local) = match planned {
        Ok(attempts) => {
            let primary = &attempts[0];
            (
                true,
                Some(primary.endpoint.destination_label.clone()),
                primary.endpoint.is_local,
            )
        }
        Err(_) => (false, None, false),
    };

    Ok(VoiceUploadLimits {
        max_bytes: MAX_VOICE_BYTES,
        client_stop_bytes: CLIENT_STOP_BYTES,
        max_duration_seconds: MAX_DURATION_SECONDS,
        client_stop_duration_seconds: CLIENT_STOP_DURATION_SECONDS,
        chunk_seconds: CHUNK_SECONDS,
        accepted_mimes: ACCEPTED_MIMES,
        speech_configured,
        destination_label,
        destination_local,
    })
}

/// VOICE-B02: open (or idempotently resume) a resumable chunked upload session bound to `user`.
pub async fn open(user: &User, input: OpenUploadInput) -> laravel::Result<VoiceUploadState> {
    let base_mime = normalize_mime(&input.declared_mime);
    if !ACCEPTED_MIMES.contains(&base_mime.as_str()) {
        invalid!(declared_mime => "unsupported");
    }
    if let Some(expected) = input.expected_bytes
        && (expected <= 0 || u64::try_from(expected).unwrap_or(u64::MAX) > MAX_VOICE_BYTES)
    {
        invalid!(expected_bytes => "max_size");
    }
    if let Some(duration) = input.duration_seconds
        && !(0..=MAX_DURATION_SECONDS).contains(&duration)
    {
        invalid!(duration_seconds => "max_duration");
    }

    let (target_type, target_id) = validate_target(user, input.target_type.as_deref(), input.target_id).await?;

    let now: Timestamp = laravel::now().into();
    let key = input
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);

    if let Some(ref idem) = key
        && let Some(existing) = VoiceUpload::query()
            .filter(
                VoiceUpload::owner_id.eq(user.id)
                    & VoiceUpload::idempotency_key.eq(idem)
                    & (VoiceUpload::status.eq(VoiceUploadStatus::Open)
                        | VoiceUpload::status.eq(VoiceUploadStatus::Committed)),
            )
            .order_by(VoiceUpload::created_at.desc())
            .first()
            .await?
    {
        if existing.status == VoiceUploadStatus::Committed || !existing.is_expired(now) {
            return Ok(VoiceUploadState::from(&existing));
        }

        // Expire stale `open` row immediately so the partial unique index frees this key before nightly purge.
        VoiceUpload::query()
            .filter(VoiceUpload::id.eq(existing.id) & VoiceUpload::status.eq(VoiceUploadStatus::Open))
            .update()
            .status(VoiceUploadStatus::Expired)
            .await?;
        if let Ok(disk) = storage::disk(VOICE_DISK) {
            let _ = disk.delete_directory(&upload_dir(existing.id)).await;
        }
    }

    let expires_at: Timestamp = laravel::now().plus(UPLOAD_EXPIRY_HOURS.hours()).into();
    let created = create!(VoiceUpload {
        owner_id: user.id,
        idempotency_key: key.clone(),
        mode: input.mode,
        target_type,
        target_id,
        declared_mime: base_mime,
        filename: input.filename,
        expected_bytes: input.expected_bytes,
        duration_seconds: input.duration_seconds,
        captured_at: input.captured_at,
        captured_at_uncertain: input.captured_at_uncertain,
        diarize: input.diarize,
        expires_at,
    })
    .await;

    let upload = match created {
        Ok(upload) => upload,
        Err(error) => {
            // Concurrent retry with the same idempotency_key hit the partial unique index: return the winner.
            if let Some(ref idem) = key
                && let Some(existing) = VoiceUpload::query()
                    .filter(
                        VoiceUpload::owner_id.eq(user.id)
                            & VoiceUpload::idempotency_key.eq(idem)
                            & (VoiceUpload::status.eq(VoiceUploadStatus::Open)
                                | VoiceUpload::status.eq(VoiceUploadStatus::Committed)),
                    )
                    .order_by(VoiceUpload::created_at.desc())
                    .first()
                    .await?
            {
                return Ok(VoiceUploadState::from(&existing));
            }
            return Err(error);
        }
    };

    Ok(VoiceUploadState::from(&upload))
}

/// VOICE-B02: authenticate, verify per-chunk SHA-256, reject conflicting retries (`409`), and store chunk.
pub async fn put_chunk(
    user: &User,
    upload: &VoiceUpload,
    seq: u32,
    expected_sha256: &str,
    bytes: &[u8],
) -> laravel::Result<VoiceUploadState> {
    user.authorize(VoiceUploadPolicy::update, upload).await?;

    if seq >= MAX_VOICE_CHUNKS {
        invalid!(seq => "max_chunks");
    }
    if bytes.is_empty() {
        invalid!(chunk => "empty");
    }
    let expected_hex = expected_sha256.trim().to_ascii_lowercase();
    if expected_hex.len() != 64 || !expected_hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        invalid!(sha256 => "invalid");
    }

    let actual_hex = sha256(bytes);
    if actual_hex != expected_hex {
        invalid!(sha256 => "mismatch");
    }

    let upload_id = upload.id;
    let byte_len = bytes.len() as u64;
    let part_path = chunk_path(upload_id, seq);

    db::transaction(async |_| {
        let Some(locked) = VoiceUpload::query()
            .filter(VoiceUpload::id.eq(upload_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Err(laravel::abort(404));
        };

        let now: Timestamp = laravel::now().into();
        if locked.status != VoiceUploadStatus::Open || locked.is_expired(now) {
            invalid!(upload => "not_open");
        }

        let mut chunks = locked.received_chunks.0.clone();
        if let Some(existing) = chunks.iter().find(|chunk| chunk.seq == seq) {
            if existing.sha256 == actual_hex && existing.byte_len == byte_len {
                return Ok(VoiceUploadState::from(&locked));
            }
            // VOICE-B02: conflicting chunk retry for an already-received sequence.
            return Err(laravel::abort(409));
        }

        let current_total = u64::try_from(locked.total_bytes).unwrap_or(0);
        let next_total = current_total.saturating_add(byte_len);
        if next_total > MAX_VOICE_BYTES {
            invalid!(chunk => "max_size");
        }

        storage::disk(VOICE_DISK)?.put(&part_path, bytes.to_vec()).await?;

        chunks.push(VoiceChunkMeta {
            seq,
            byte_len,
            sha256: actual_hex,
        });
        chunks.sort_by_key(|chunk| chunk.seq);

        let next_total_i64 = i64::try_from(next_total).unwrap_or(i64::MAX);
        let new_expiry: Timestamp = laravel::now().plus(UPLOAD_EXPIRY_HOURS.hours()).into();
        VoiceUpload::query()
            .filter(VoiceUpload::id.eq(upload_id))
            .update()
            .received_chunks(Json(chunks.clone()))
            .total_bytes(next_total_i64)
            .expires_at(new_expiry)
            .await?;

        Ok(VoiceUploadState {
            upload_id,
            status: VoiceUploadStatus::Open,
            received_sequences: chunks.iter().map(|chunk| chunk.seq).collect(),
            total_bytes: next_total_i64,
            capture_id: None,
            expires_at: new_expiry,
        })
    })
    .await
}

/// VOICE-B02: report received sequences so an interrupted client resumes without duplicating chunks.
pub async fn status(user: &User, upload: &VoiceUpload) -> laravel::Result<VoiceUploadState> {
    user.authorize(VoiceUploadPolicy::view, upload).await?;

    Ok(VoiceUploadState::from(upload))
}

/// VOICE-B02, VOICE-B03, VOICE-B04: verify contiguous chunks, ordered SHA-256, magic bytes, and caps;
/// commit once per owner/upload; persist capture and dispatch `TranscribeVoiceCapture` after commit.
pub async fn commit(user: &User, upload: &VoiceUpload, input: CommitUploadInput) -> laravel::Result<VoiceCaptureView> {
    user.authorize(VoiceUploadPolicy::update, upload).await?;

    let expected_hex = input.sha256.trim().to_ascii_lowercase();
    if expected_hex.len() != 64 || !expected_hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        invalid!(sha256 => "invalid");
    }
    if input.expected_chunks == 0 || input.expected_chunks > MAX_VOICE_CHUNKS {
        invalid!(expected_chunks => "max_chunks");
    }

    let upload_id = upload.id;

    let (capture, should_dispatch) = db::transaction(async |_| {
        let Some(locked) = VoiceUpload::query()
            .filter(VoiceUpload::id.eq(upload_id))
            .lock_for_update()
            .first()
            .await?
        else {
            return Err(laravel::abort(404));
        };

        // Idempotent replay: concurrent or retried commit returns the existing capture.
        if locked.status == VoiceUploadStatus::Committed
            && let Some(capture_id) = locked.capture_id
            && let Some(existing) = VoiceCapture::find(capture_id).await?
        {
            return Ok((existing, false));
        }

        let now: Timestamp = laravel::now().into();
        if locked.status != VoiceUploadStatus::Open || locked.is_expired(now) {
            invalid!(upload => "not_open");
        }

        let duration = input.duration_seconds.or(locked.duration_seconds).unwrap_or(0);
        if !(0..=MAX_DURATION_SECONDS).contains(&duration) {
            invalid!(duration_seconds => "max_duration");
        }

        // Verify contiguous chunk sequences 0..expected_chunks.
        let mut chunks = locked.received_chunks.0.clone();
        chunks.sort_by_key(|chunk| chunk.seq);
        if chunks.len() != input.expected_chunks as usize {
            invalid!(chunks => "missing_chunks");
        }
        for (idx, chunk) in chunks.iter().enumerate() {
            if chunk.seq != idx as u32 {
                invalid!(chunks => "missing_chunks");
            }
        }

        // Stream chunks in order, verifying whole-recording SHA-256 and audio magic bytes.
        let disk = storage::disk(VOICE_DISK)?;
        let mut assembled = Vec::with_capacity(usize::try_from(locked.total_bytes).unwrap_or(0));
        let mut hasher = Sha256::new();

        for chunk in &chunks {
            let path = chunk_path(upload_id, chunk.seq);
            let data = disk
                .get_with_limit(&path, MAX_VOICE_BYTES)
                .await
                .map_err(|_| laravel::abort_with(422, "Missing staged audio chunk."))?;
            if assembled.len() as u64 + data.len() as u64 > MAX_VOICE_BYTES {
                invalid!(chunks => "max_size");
            }
            hasher.update(&data);
            assembled.extend_from_slice(&data);
        }

        let actual_sha: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        if actual_sha != expected_hex {
            invalid!(sha256 => "mismatch");
        }

        let Some((detected_mime, ext)) = detect_audio_type(&assembled) else {
            invalid!(audio => "invalid_audio");
        };

        let capture_id = laravel::str::uuid7();
        let final_path = format!("captures/{capture_id}.{ext}");
        let total_bytes = i64::try_from(assembled.len()).unwrap_or(i64::MAX);
        disk.put(&final_path, assembled).await?;

        let (audio_expires_at, transcript_expires_at) = voice_captures::retention_windows().await?;

        // Check active speech destination & budget pre-admission: if refused, retain verified capture
        // privately within retention for manual retry (VOICE-B04).
        let (status, error_code, destination_label, destination_local, dispatch_job) =
            match providers::plan_attempts(AiModality::Speech, Some(user), None).await? {
                Ok(attempts) => {
                    let primary = &attempts[0];
                    (
                        VoiceCaptureStatus::PendingTranscription,
                        None,
                        Some(primary.endpoint.destination_label.clone()),
                        primary.endpoint.is_local,
                        true,
                    )
                }
                Err(refusal) => (
                    VoiceCaptureStatus::Failed,
                    Some(refusal.code().to_owned()),
                    None,
                    false,
                    false,
                ),
            };

        let captured_at = input.captured_at.or(locked.captured_at).unwrap_or(now);
        let captured_at_uncertain = input.captured_at_uncertain.unwrap_or(locked.captured_at_uncertain);

        let capture = create!(VoiceCapture {
            id: capture_id,
            owner_id: user.id,
            upload_id: locked.id,
            mode: locked.mode,
            target_type: locked.target_type,
            target_id: locked.target_id,
            status,
            audio_path: final_path,
            audio_mime: detected_mime.to_owned(),
            audio_bytes: total_bytes,
            audio_sha256: actual_sha,
            duration_seconds: duration,
            captured_at,
            captured_at_uncertain,
            diarize: locked.diarize,
            approved_destination_label: destination_label,
            approved_destination_local: destination_local,
            error_code,
            audio_expires_at,
            transcript_expires_at,
        })
        .await?;

        VoiceUpload::query()
            .filter(VoiceUpload::id.eq(upload_id))
            .update()
            .status(VoiceUploadStatus::Committed)
            .capture_id(capture.id)
            .await?;

        // Remove temporary staged chunks only after the transaction commits.
        let staging_dir = upload_dir(upload_id);
        db::after_commit(async move || {
            if let Ok(voice_disk) = storage::disk(VOICE_DISK) {
                let _ = voice_disk.delete_directory(&staging_dir).await;
            }
            Ok(())
        })
        .await?;

        Ok((capture, dispatch_job))
    })
    .await?;

    // VOICE-B03: dispatch only after DB commit and stamp `dispatched_at` only after push succeeds,
    // so a crash between commit and queue push leaves `dispatched_at IS NULL` for ReconcileVoiceCaptures.
    if should_dispatch {
        TranscribeVoiceCapture {
            capture_id: capture.id,
            generation: capture.attempt_generation,
        }
        .dispatch()
        .await?;

        let dispatched_at: Timestamp = laravel::now().into();
        VoiceCapture::query()
            .filter(VoiceCapture::id.eq(capture.id) & VoiceCapture::attempt_generation.eq(capture.attempt_generation))
            .update()
            .dispatched_at(dispatched_at)
            .await?;
    }

    let now: Timestamp = laravel::now().into();
    Ok(VoiceCaptureView::from_model(&capture, now, Vec::new()))
}

/// VOICE-B02: abandon an open upload session and delete any staged chunk files.
pub async fn abandon(user: &User, upload: &VoiceUpload) -> laravel::Result<()> {
    user.authorize(VoiceUploadPolicy::update, upload).await?;

    if upload.status == VoiceUploadStatus::Committed {
        invalid!(upload => "already_committed");
    }

    VoiceUpload::query()
        .filter(VoiceUpload::id.eq(upload.id) & VoiceUpload::status.eq(VoiceUploadStatus::Open))
        .update()
        .status(VoiceUploadStatus::Abandoned)
        .await?;

    let staging_dir = upload_dir(upload.id);
    if let Ok(disk) = storage::disk(VOICE_DISK) {
        let _ = disk.delete_directory(&staging_dir).await;
    }

    Ok(())
}

/// Inspects raw magic bytes to verify uploaded audio (never trusting client filename or MIME).
pub fn detect_audio_type(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.len() < 4 {
        return None;
    }
    // WebM / Matroska EBML header
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        return Some(("audio/webm", "webm"));
    }
    // ISO-BMFF / MP4 / M4A (`ftyp` box at byte offset 4)
    if bytes.len() >= 8 && &bytes[4..8] == b"ftyp" {
        return Some(("audio/mp4", "m4a"));
    }
    // Ogg container (Opus / Vorbis)
    if bytes.starts_with(b"OggS") {
        return Some(("audio/ogg", "ogg"));
    }
    // RIFF WAVE
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE" {
        return Some(("audio/wav", "wav"));
    }
    // FLAC
    if bytes.starts_with(b"fLaC") {
        return Some(("audio/flac", "flac"));
    }
    // MP3 (ID3 tag or MPEG frame sync)
    if bytes.starts_with(b"ID3") || (bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0) {
        return Some(("audio/mpeg", "mp3"));
    }

    None
}

pub fn upload_dir(upload_id: Uuid) -> String {
    format!("uploads/{upload_id}")
}

fn chunk_path(upload_id: Uuid, seq: u32) -> String {
    format!("uploads/{upload_id}/{seq:06}.part")
}

fn normalize_mime(raw: &str) -> String {
    raw.split(';').next().unwrap_or_default().trim().to_ascii_lowercase()
}

/// Validates contextual dictation targets (`note` or `committee`) strictly against the caller's live access policy.
async fn validate_target(
    user: &User,
    raw_type: Option<&str>,
    raw_id: Option<Uuid>,
) -> laravel::Result<(Option<String>, Option<Uuid>)> {
    let target_type = raw_type.map(str::trim).filter(|value| !value.is_empty());
    match (target_type, raw_id) {
        (None, None) => Ok((None, None)),
        (Some("note"), Some(id)) => {
            let viewer = user.viewer_scope().await?;
            let Some(note) = Note::query()
                .filter(Note::id.eq(id) & Note::live())
                .filter(Note::visible_to(viewer))
                .first()
                .await?
            else {
                return Err(laravel::abort(404));
            };
            user.authorize(NotePolicy::update, &note).await?;
            Ok((Some("note".to_owned()), Some(note.id)))
        }
        (Some("committee"), Some(id)) => {
            let viewer = user.viewer_scope().await?;
            let Some(committee) = Committee::query()
                .filter(Committee::id.eq(id) & Committee::active())
                .filter(Committee::visible_to(viewer))
                .first()
                .await?
            else {
                return Err(laravel::abort(404));
            };
            user.authorize(CommitteePolicy::view, &committee).await?;
            Ok((Some("committee".to_owned()), Some(committee.id)))
        }
        _ => invalid!(target_type => "invalid"),
    }
}
