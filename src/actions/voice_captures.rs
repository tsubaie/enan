use laravel::ai::TranscriptionSegment as SdkSegment;
use laravel::auth::Authorizable;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::validation::invalid;
use serde::Serialize;

use crate::actions::{ai_settings, settings as settings_actions};
use crate::ai::egress::ValidatedEndpoint;
use crate::ai::providers;
use crate::config::filesystems::VOICE_DISK;
use crate::jobs::TranscribeVoiceCapture;
use crate::models::{
    AiModality, AiProposal, AiRun, ProposalStatus, TranscriptSegment, User, VoiceCapture, VoiceCaptureMode,
    VoiceCapturePolicy, VoiceCaptureStatus, VoiceUpload, VoiceUploadStatus,
};

const DEFAULT_AUDIO_RETENTION_DAYS: i64 = 7;
const DEFAULT_TRANSCRIPT_RETENTION_DAYS: i64 = 7;

#[derive(Debug, Serialize)]
pub struct VoiceCaptureView {
    pub id: Uuid,
    pub mode: VoiceCaptureMode,
    pub status: VoiceCaptureStatus,
    pub duration_seconds: i32,
    pub captured_at: Timestamp,
    pub captured_at_uncertain: bool,
    pub has_audio: bool,
    pub transcript: Option<String>,
    pub segments: Vec<TranscriptSegment>,
    pub error_code: Option<String>,
    pub transcribed_at: Option<Timestamp>,
    pub audio_expires_at: Option<Timestamp>,
    pub transcript_expires_at: Option<Timestamp>,
}

impl VoiceCaptureView {
    pub fn from_model(capture: &VoiceCapture, now: Timestamp) -> Self {
        let expired = capture.is_transcript_expired(now);
        Self {
            id: capture.id,
            mode: capture.mode,
            status: if expired {
                VoiceCaptureStatus::Expired
            } else {
                capture.status
            },
            duration_seconds: capture.duration_seconds,
            captured_at: capture.captured_at,
            captured_at_uncertain: capture.captured_at_uncertain,
            has_audio: capture.has_live_audio(now),
            transcript: (!expired).then(|| capture.transcript.clone()).flatten(),
            segments: if expired {
                Vec::new()
            } else {
                capture
                    .transcript_segments
                    .as_ref()
                    .map(|items| items.0.clone())
                    .unwrap_or_default()
            },
            error_code: capture.error_code.clone(),
            transcribed_at: capture.transcribed_at,
            audio_expires_at: capture.audio_expires_at,
            transcript_expires_at: capture.transcript_expires_at,
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct VoicePurgeReport {
    pub expired_uploads: usize,
    pub deleted_audio_files: usize,
    pub expired_transcripts: usize,
    pub expired_proposals: usize,
}

/// VOICE-B06: return a capture strictly to its recorder (404 for anyone else, including admins).
pub async fn show(user: &User, capture: &VoiceCapture) -> laravel::Result<VoiceCaptureView> {
    user.authorize(VoiceCapturePolicy::view, capture).await?;

    let now: Timestamp = laravel::now().into();
    Ok(VoiceCaptureView::from_model(capture, now))
}

/// VOICE-B05, VOICE-B06: stream private audio only to its recorder while retained and unexpired.
pub async fn audio(user: &User, capture: &VoiceCapture) -> laravel::Result<FileResponse> {
    user.authorize(VoiceCapturePolicy::view, capture).await?;

    let now: Timestamp = laravel::now().into();
    if !capture.has_live_audio(now) {
        return Err(laravel::abort(404));
    }

    let Some(path) = capture.audio_path.as_deref() else {
        return Err(laravel::abort(404));
    };

    storage::disk(VOICE_DISK)?
        .response(path)
        .map(|response| response.content_type(capture.audio_mime.as_str()))
}

/// AI-B03: returns true whenever an external destination differs from what the recorder approved
/// (either local -> external or external provider A -> external provider B).
pub fn destination_changed(approved_local: bool, approved_label: Option<&str>, endpoint: &ValidatedEndpoint) -> bool {
    if endpoint.is_local {
        return false;
    }
    if approved_local {
        return true;
    }
    approved_label.is_some_and(|previous| previous != endpoint.destination_label)
}

/// AI-B03, VOICE-B04: manually retry transcription for a failed or cancelled capture owned by `user`.
pub async fn retry(
    user: &User,
    capture: &VoiceCapture,
    confirm_destination_change: bool,
) -> laravel::Result<VoiceCaptureView> {
    user.authorize(VoiceCapturePolicy::update, capture).await?;

    let now: Timestamp = laravel::now().into();
    if capture.is_transcript_expired(now) || !capture.has_live_audio(now) {
        invalid!(capture => "audio_expired");
    }
    if !matches!(
        capture.status,
        VoiceCaptureStatus::Failed | VoiceCaptureStatus::Cancelled
    ) {
        invalid!(capture => "not_retryable");
    }

    // VOICE-B04: never start a new paid attempt while an uncertain/in-flight run is unreconciled.
    if let Some(run_id) = capture.active_run_id
        && let Some(run) = AiRun::find(run_id).await?
        && matches!(
            run.status.as_str(),
            AiRun::STATUS_UNCERTAIN | AiRun::STATUS_RUNNING | AiRun::STATUS_RESERVED
        )
    {
        invalid!(capture => "uncertain_run_pending");
    }

    let attempts = match providers::plan_attempts(AiModality::Speech, Some(user), None).await? {
        Ok(attempts) => attempts,
        Err(refusal) => invalid!(ai => refusal.code()),
    };
    let primary = &attempts[0];

    if destination_changed(
        capture.approved_destination_local,
        capture.approved_destination_label.as_deref(),
        &primary.endpoint,
    ) && !confirm_destination_change
    {
        invalid!(destination => "destination_changed");
    }

    let next_generation = capture.attempt_generation.saturating_add(1);
    let (updated, won_retry) = laravel::db::transaction(async |_| {
        let changed = VoiceCapture::query()
            .filter(VoiceCapture::id.eq(capture.id) & VoiceCapture::attempt_generation.eq(capture.attempt_generation))
            .update()
            .status(VoiceCaptureStatus::PendingTranscription)
            .attempt_generation(next_generation)
            .error_code(None::<String>)
            .approved_destination_label(primary.endpoint.destination_label.clone())
            .approved_destination_local(primary.endpoint.is_local)
            .dispatched_at(None::<Timestamp>)
            .await?;

        Ok((VoiceCapture::find_or_fail(capture.id).await?, changed > 0))
    })
    .await?;

    // VOICE-B03: dispatch only when this request won the generation bump, after DB commit.
    if won_retry {
        TranscribeVoiceCapture {
            capture_id: updated.id,
            generation: next_generation,
        }
        .dispatch()
        .await?;

        let dispatched_at: Timestamp = laravel::now().into();
        VoiceCapture::query()
            .filter(VoiceCapture::id.eq(updated.id) & VoiceCapture::attempt_generation.eq(next_generation))
            .update()
            .dispatched_at(dispatched_at)
            .await?;
    }

    Ok(VoiceCaptureView::from_model(&updated, now))
}

/// Computes `(audio_expires_at, transcript_expires_at)` from workspace retention settings (`VOICE-B05`, `VOICE-B06`).
pub async fn retention_windows() -> laravel::Result<(Option<Timestamp>, Option<Timestamp>)> {
    let mode = settings_actions::text("ai.voice_retention_mode")
        .await
        .unwrap_or_else(|_| "review_or_days".to_owned());
    let audio_days = settings_actions::whole("ai.voice_retention_days")
        .await
        .ok()
        .and_then(|days| i64::try_from(days).ok())
        .unwrap_or(DEFAULT_AUDIO_RETENTION_DAYS)
        .max(1);
    let transcript_days = settings_actions::whole("ai.transcript_retention_days")
        .await
        .ok()
        .and_then(|days| i64::try_from(days).ok())
        .unwrap_or(DEFAULT_TRANSCRIPT_RETENTION_DAYS)
        .max(1);

    let audio_expires_at = match mode.as_str() {
        "indefinite" => None,
        // `after_transcription` deletes immediately in the job, with a 7-day safety ceiling if transcription fails.
        "after_transcription" => Some(laravel::now().plus(audio_days.days()).into()),
        _ => Some(laravel::now().plus(audio_days.days()).into()),
    };
    let transcript_expires_at = Some(laravel::now().plus(transcript_days.days()).into());

    Ok((audio_expires_at, transcript_expires_at))
}

/// Coalesces consecutive word-level segments (such as ElevenLabs `scribe_v2`) sharing the same
/// speaker within a 1.5-second gap into readable dialogue turns (`VOICE-B03`).
pub fn coalesce_segments(raw: Vec<SdkSegment>) -> Vec<TranscriptSegment> {
    let mut out: Vec<TranscriptSegment> = Vec::new();

    for segment in raw {
        let text = segment.text.trim();
        if text.is_empty() {
            continue;
        }
        let speaker = (!segment.speaker.trim().is_empty()).then(|| segment.speaker.trim().to_owned());

        if let Some(last) = out.last_mut()
            && last.speaker == speaker
            && (segment.start_seconds - last.end_seconds) <= 1.5
        {
            if !last.text.ends_with(' ') && !text.starts_with(['.', ',', '?', '!', '،', '؟']) {
                last.text.push(' ');
            }
            last.text.push_str(text);
            last.end_seconds = segment.end_seconds.max(last.end_seconds);
            continue;
        }

        out.push(TranscriptSegment {
            speaker,
            start_seconds: segment.start_seconds,
            end_seconds: segment.end_seconds,
            text: text.to_owned(),
        });
    }

    out
}

/// Deletes a capture's private audio file from `VOICE_DISK` and stamps `audio_deleted_at` (`VOICE-B05`).
pub async fn delete_audio_file(capture: &VoiceCapture) -> laravel::Result<bool> {
    let Some(path) = capture.audio_path.as_deref() else {
        return Ok(false);
    };

    let disk = storage::disk(VOICE_DISK)?;
    if disk.exists(path).await.unwrap_or(false) {
        disk.delete(path).await?;
    }

    let now: Timestamp = laravel::now().into();
    VoiceCapture::query()
        .filter(VoiceCapture::id.eq(capture.id))
        .update()
        .audio_path(None::<String>)
        .audio_deleted_at(now)
        .await?;

    Ok(true)
}

/// VOICE-B05, VOICE-B06, VOICE-B07: enforce private retention even while AI is disabled.
pub async fn purge_expired() -> laravel::Result<VoicePurgeReport> {
    let now: Timestamp = laravel::now().into();
    let mode = settings_actions::text("ai.voice_retention_mode")
        .await
        .unwrap_or_else(|_| "review_or_days".to_owned());
    let disk = storage::disk(VOICE_DISK)?;
    let mut report = VoicePurgeReport::default();

    // 1. Expire idle partial uploads older than 24 hours and remove staged chunks.
    let stale_uploads = VoiceUpload::query()
        .filter(VoiceUpload::status.eq(VoiceUploadStatus::Open) & VoiceUpload::expires_at.le(now))
        .get()
        .await?;

    for upload in stale_uploads {
        let staging_dir = crate::actions::voice_uploads::upload_dir(upload.id);
        let _ = disk.delete_directory(&staging_dir).await;
        VoiceUpload::query()
            .filter(VoiceUpload::id.eq(upload.id))
            .update()
            .status(VoiceUploadStatus::Expired)
            .await?;
        report.expired_uploads += 1;
    }

    // 2. Delete expired or post-review audio files (retrying any physical deletions where `audio_path` remains).
    let captures_with_audio = VoiceCapture::query()
        .filter(VoiceCapture::audio_path.is_not_null())
        .get()
        .await?;

    for capture in captures_with_audio {
        let due_by_time = capture.audio_expires_at.is_some_and(|at| at <= now);
        let due_by_review = mode == "review_or_days" && capture.review_completed_at.is_some();
        let due_by_transcript = mode == "after_transcription" && capture.transcribed_at.is_some();

        if (due_by_time || due_by_review || due_by_transcript) && delete_audio_file(&capture).await? {
            report.deleted_audio_files += 1;
        }
    }

    // 3. Scrub expired private transcripts.
    let expired_transcripts = VoiceCapture::query()
        .filter(
            VoiceCapture::transcript_expires_at.is_not_null()
                & VoiceCapture::transcript_expires_at.le(now)
                & VoiceCapture::status.ne(VoiceCaptureStatus::Expired),
        )
        .update()
        .status(VoiceCaptureStatus::Expired)
        .transcript(None::<String>)
        .transcript_segments(None::<laravel::db::Json<Vec<TranscriptSegment>>>)
        .await?;
    report.expired_transcripts = usize::try_from(expired_transcripts).unwrap_or(0);

    // 4. Expire pending private AI proposals past their expiry window.
    let expired_proposals = AiProposal::query()
        .filter(AiProposal::pending() & AiProposal::expires_at.is_not_null() & AiProposal::expires_at.le(now))
        .update()
        .status(ProposalStatus::Expired)
        .await?;
    report.expired_proposals = usize::try_from(expired_proposals).unwrap_or(0);

    Ok(report)
}

/// VOICE-B03: recover committed captures whose post-commit dispatch was interrupted before queue push.
pub async fn reconcile_undispatched() -> laravel::Result<usize> {
    if !ai_settings::enabled().await? {
        return Ok(0);
    }

    let now: Timestamp = laravel::now().into();
    let cutoff: Timestamp = laravel::now().minus(30.seconds()).into();
    let stuck = VoiceCapture::query()
        .filter(
            VoiceCapture::status.eq(VoiceCaptureStatus::PendingTranscription)
                & VoiceCapture::dispatched_at.is_null()
                & VoiceCapture::created_at.le(cutoff),
        )
        .order_by(VoiceCapture::created_at)
        .limit(50)
        .get()
        .await?;

    let mut recovered = 0;
    for capture in stuck {
        if capture.is_transcript_expired(now) || !capture.has_live_audio(now) {
            continue;
        }
        let claimed = VoiceCapture::query()
            .filter(
                VoiceCapture::id.eq(capture.id)
                    & VoiceCapture::status.eq(VoiceCaptureStatus::PendingTranscription)
                    & VoiceCapture::dispatched_at.is_null(),
            )
            .update()
            .dispatched_at(now)
            .await?;

        if claimed > 0 {
            TranscribeVoiceCapture {
                capture_id: capture.id,
                generation: capture.attempt_generation,
            }
            .dispatch()
            .await?;
            recovered += 1;
        }
    }

    Ok(recovered)
}
