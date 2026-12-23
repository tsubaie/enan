use laravel::ai::{self, Attachment};
use laravel::context;
use laravel::db::Json;
use laravel::prelude::*;
use laravel::queue::{Queueable, job};
use laravel::storage;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::actions::{ai_settings, settings as settings_actions, voice_captures, voice_uploads};
use crate::ai::budget::{self, ReservationRequest, Settlement};
use crate::ai::capabilities::{self, ModelPricing};
use crate::ai::providers::{self, ResolvedAttempt};
use crate::config::filesystems::VOICE_DISK;
use crate::events::VoiceCaptureReady;
use crate::jobs::PlanVoiceCapture;
use crate::models::{AiModality, AiProviderKind, User, VoiceCapture, VoiceCaptureMode, VoiceCaptureStatus};
use crate::support::settings::TIMEZONE;

const OPENAI_DIARIZE_MODEL: &str = "gpt-4o-transcribe-diarize";

fn effective_speech_attempt(attempt: &ResolvedAttempt, diarize: bool) -> (&str, ModelPricing) {
    if diarize && attempt.provider == AiProviderKind::Openai {
        let pricing = capabilities::find_qualified(AiProviderKind::Openai, AiModality::Speech, OPENAI_DIARIZE_MODEL)
            .map(|qualified| qualified.pricing)
            .unwrap_or(attempt.pricing);
        (OPENAI_DIARIZE_MODEL, pricing)
    } else {
        (attempt.model.as_str(), attempt.pricing)
    }
}

/// VOICE-B03, VOICE-B04, AI-B03, AI-B04, AI-B10:
/// Durable private transcription job on the dedicated `voice` queue.
/// Carries only opaque IDs (`capture_id`, `generation`) — never audio, transcripts, or secrets.
#[derive(Queueable)]
pub struct TranscribeVoiceCapture {
    pub capture_id: Uuid,
    pub generation: i32,
}

#[job(queue = "voice", tries = 2, timeout = 360.seconds())]
impl TranscribeVoiceCapture {
    pub async fn handle(self) -> laravel::Result<()> {
        // Seed workspace timezone into background job context.
        if let Ok(tz) = settings_actions::text("workspace.timezone").await {
            context::add_hidden(TIMEZONE, tz);
        }

        let Some(capture) = VoiceCapture::find(self.capture_id).await? else {
            return Ok(());
        };

        // Fence stale or already-claimed runs (VOICE-B03, VOICE-B07).
        if capture.attempt_generation != self.generation || capture.status != VoiceCaptureStatus::PendingTranscription {
            return Ok(());
        }

        let now: Timestamp = laravel::now().into();
        if capture.is_transcript_expired(now) || !capture.has_live_audio(now) {
            fail_fenced(capture.id, self.generation, "audio_expired").await?;
            return Ok(());
        }

        // Recheck active owner, AI enablement, and member access before touching any provider (AI-B03, AI-B14).
        let Some(owner) = User::find(capture.owner_id).await? else {
            cancel_fenced(capture.id, self.generation, "account_revoked").await?;
            return Ok(());
        };
        if !owner.is_active {
            cancel_fenced(capture.id, self.generation, "account_revoked").await?;
            return Ok(());
        }
        if !ai_settings::enabled().await? || !providers::allows(&owner).await? {
            cancel_fenced(capture.id, self.generation, "ai_disabled").await?;
            return Ok(());
        }

        let attempts = match providers::plan_attempts(AiModality::Speech, Some(&owner), None).await? {
            Ok(attempts) => attempts,
            Err(refusal) => {
                fail_fenced(capture.id, self.generation, refusal.code()).await?;
                return Ok(());
            }
        };

        // AI-B03: any change to a different external destination (local->external or external A->B) requires consent.
        let primary = &attempts[0];
        if voice_captures::destination_changed(
            capture.approved_destination_local,
            capture.approved_destination_label.as_deref(),
            &primary.endpoint,
        ) {
            fail_fenced(capture.id, self.generation, "destination_changed").await?;
            return Ok(());
        }

        // Claim execution strictly once per active attempt (`PendingTranscription -> Transcribing`, VOICE-B03).
        let claimed = VoiceCapture::query()
            .filter(
                VoiceCapture::id.eq(capture.id)
                    & VoiceCapture::attempt_generation.eq(self.generation)
                    & VoiceCapture::status.eq(VoiceCaptureStatus::PendingTranscription),
            )
            .update()
            .status(VoiceCaptureStatus::Transcribing)
            .await?;
        if claimed == 0 {
            return Ok(());
        }

        let Some(audio_path) = capture.audio_path.as_deref() else {
            fail_fenced(capture.id, self.generation, "audio_missing").await?;
            return Ok(());
        };
        let audio_bytes = match storage::disk(VOICE_DISK)?
            .get_with_limit(audio_path, voice_uploads::MAX_VOICE_BYTES)
            .await
        {
            Ok(bytes) => bytes,
            Err(_) => {
                fail_fenced(capture.id, self.generation, "audio_missing").await?;
                return Ok(());
            }
        };

        // Imported audio may arrive with `duration_seconds == 0`; reserve up to the 900s hard cap
        // so monthly budget caps cannot be bypassed (unused reservation is refunded on settlement).
        let billable_seconds = if capture.duration_seconds <= 0 {
            u64::try_from(voice_uploads::MAX_DURATION_SECONDS).unwrap_or(900)
        } else {
            u64::try_from(capture.duration_seconds.max(60)).unwrap_or(60)
        };
        let (primary_model, _) = effective_speech_attempt(primary, capture.diarize);
        let max_cost_micros = attempts.iter().try_fold(0_u64, |sum, attempt| {
            let (_, pricing) = effective_speech_attempt(attempt, capture.diarize);
            capabilities::audio_cost_micros(pricing, billable_seconds).map(|cost| sum.saturating_add(cost))
        });

        let reservation = match budget::reserve(ReservationRequest {
            actor_id: Some(owner.id),
            capability: "voice_transcribe".to_owned(),
            source_type: Some("voice_capture".to_owned()),
            source_id: Some(capture.id),
            source_revision: None,
            generation: self.generation,
            provider: primary.provider.as_str().to_owned(),
            model: primary_model.to_owned(),
            destination_kind: primary.endpoint.destination_kind().to_owned(),
            destination_label: primary.endpoint.destination_label.clone(),
            max_cost_micros,
        })
        .await?
        {
            Ok(reservation) => reservation,
            Err(refusal) => {
                fail_fenced(capture.id, self.generation, refusal.code()).await?;
                return Ok(());
            }
        };

        VoiceCapture::query()
            .filter(VoiceCapture::id.eq(capture.id) & VoiceCapture::attempt_generation.eq(self.generation))
            .update()
            .active_run_id(reservation.run_id)
            .await?;

        let total_attempts = attempts.len();
        for (index, attempt) in attempts.into_iter().enumerate() {
            let attempt_num = i32::try_from(index + 1).unwrap_or(i32::MAX);
            let is_last = index + 1 == total_attempts;

            // Recheck live policy & destination consent before each fallback attempt (AI-B03).
            if index > 0 {
                if !ai_settings::enabled().await? || !providers::allows(&owner).await? {
                    budget::settle(reservation.run_id, Settlement::Cancelled { attempts: attempt_num }).await?;
                    cancel_fenced(capture.id, self.generation, "ai_disabled").await?;
                    return Ok(());
                }
                if voice_captures::destination_changed(
                    capture.approved_destination_local,
                    capture.approved_destination_label.as_deref(),
                    &attempt.endpoint,
                ) {
                    budget::settle(reservation.run_id, Settlement::Cancelled { attempts: attempt_num }).await?;
                    fail_fenced(capture.id, self.generation, "destination_changed").await?;
                    return Ok(());
                }
            }

            // SDK qualification rule (#170): switch OpenAI to `gpt-4o-transcribe-diarize` when diarizing,
            // omit `.language(...)` by default for mixed AR+EN, and override the 30s default timeout to 300s.
            let (model, pricing) = effective_speech_attempt(&attempt, capture.diarize);

            let mut request = ai::transcribe(Attachment::from_bytes(&audio_bytes, &capture.audio_mime))
                .provider(attempt.target.clone())
                .model(model)
                .timeout(300.seconds());
            if capture.diarize {
                request = request.diarize();
            }

            match request.await {
                Ok(response) => {
                    let reported_seconds = response
                        .usage
                        .audio_seconds
                        .map(|secs| secs.ceil().max(1.0) as u64)
                        .unwrap_or(billable_seconds);
                    let actual_micros = capabilities::audio_cost_micros(pricing, reported_seconds).unwrap_or(0);

                    budget::settle(
                        reservation.run_id,
                        Settlement::Completed {
                            actual_micros,
                            input_tokens: response.usage.input_tokens,
                            output_tokens: response.usage.output_tokens,
                            audio_seconds: u32::try_from(reported_seconds).unwrap_or(u32::MAX),
                            attempts: attempt_num,
                        },
                    )
                    .await?;

                    let segments = voice_captures::coalesce_segments(response.segments);
                    let now_done: Timestamp = laravel::now().into();

                    // Persist transcript fenced by active `attempt_generation` so stale workers cannot overwrite (VOICE-B03).
                    let next_status = if capture.mode == VoiceCaptureMode::Transcript {
                        VoiceCaptureStatus::Ready
                    } else {
                        VoiceCaptureStatus::Transcribed
                    };

                    let persisted = VoiceCapture::query()
                        .filter(
                            VoiceCapture::id.eq(capture.id)
                                & VoiceCapture::attempt_generation.eq(self.generation)
                                & VoiceCapture::status.eq(VoiceCaptureStatus::Transcribing),
                        )
                        .update()
                        .status(next_status)
                        .transcript(response.text)
                        .transcript_segments(Json(segments))
                        .error_code(None::<String>)
                        .transcribed_at(now_done)
                        .dispatched_at(if next_status == VoiceCaptureStatus::Transcribed {
                            None::<Timestamp>
                        } else {
                            Some(now_done)
                        })
                        .await?;

                    if persisted > 0 {
                        let retention_mode = settings_actions::text("ai.voice_retention_mode")
                            .await
                            .unwrap_or_else(|_| "review_or_days".to_owned());
                        if retention_mode == "after_transcription" {
                            let _ = voice_captures::delete_audio_file(&capture).await;
                        }

                        // VOICE-B03, VOICE-B08: chain planning as a separate generation after transcript persistence.
                        if next_status == VoiceCaptureStatus::Transcribed {
                            PlanVoiceCapture {
                                capture_id: capture.id,
                                generation: self.generation,
                            }
                            .dispatch()
                            .await?;

                            VoiceCapture::query()
                                .filter(
                                    VoiceCapture::id.eq(capture.id)
                                        & VoiceCapture::attempt_generation.eq(self.generation),
                                )
                                .update()
                                .dispatched_at(now_done)
                                .await?;
                        } else {
                            VoiceCaptureReady {
                                capture_id: capture.id,
                                owner_id: capture.owner_id,
                            }
                            .dispatch()
                            .await?;
                        }
                    }

                    return Ok(());
                }
                Err(error) => {
                    let reason = providers::classify_provider_error(&error);
                    if !is_last {
                        tracing::warn!(
                            capture_id = %capture.id,
                            provider = attempt.provider.as_str(),
                            reason,
                            "Primary voice transcription failed; trying fallback"
                        );
                        continue;
                    }

                    let settlement = if reason == "timeout" {
                        Settlement::Uncertain {
                            held_micros: reservation.reserved_micros,
                            attempts: attempt_num,
                            error_code: reason,
                        }
                    } else {
                        Settlement::Failed {
                            actual_micros: 0,
                            input_tokens: 0,
                            output_tokens: 0,
                            audio_seconds: 0,
                            attempts: attempt_num,
                            error_code: reason,
                        }
                    };
                    budget::settle(reservation.run_id, settlement).await?;

                    tracing::warn!(
                        capture_id = %capture.id,
                        provider = attempt.provider.as_str(),
                        reason,
                        "Voice transcription failed"
                    );
                    fail_fenced(capture.id, self.generation, reason).await?;
                    return Ok(());
                }
            }
        }

        Ok(())
    }
}

async fn fail_fenced(capture_id: Uuid, generation: i32, code: &'static str) -> laravel::Result<()> {
    VoiceCapture::query()
        .filter(VoiceCapture::id.eq(capture_id) & VoiceCapture::attempt_generation.eq(generation))
        .update()
        .status(VoiceCaptureStatus::Failed)
        .error_code(code.to_owned())
        .await?;
    Ok(())
}

async fn cancel_fenced(capture_id: Uuid, generation: i32, code: &'static str) -> laravel::Result<()> {
    VoiceCapture::query()
        .filter(VoiceCapture::id.eq(capture_id) & VoiceCapture::attempt_generation.eq(generation))
        .update()
        .status(VoiceCaptureStatus::Cancelled)
        .error_code(code.to_owned())
        .await?;
    Ok(())
}
