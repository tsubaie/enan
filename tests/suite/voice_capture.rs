use app::actions::{backups, settings as settings_actions, voice_captures};
use app::config::filesystems::VOICE_DISK;
use app::http::handlers::{
    ai_connections, ai_settings as admin_ai_handler, exports, voice_capture_audio, voice_capture_retries,
    voice_captures as voice_captures_handler, voice_upload_limits, voice_uploads,
};
use app::jobs::{PlanVoiceCapture, PurgeVoiceData, ReconcileVoiceCaptures, TranscribeVoiceCapture};
use app::models::{
    AiProposal, AiRun, ProposalKind, ProposalStatus, User, VoiceCapture, VoiceCaptureStatus, VoiceUpload,
    VoiceUploadStatus,
};
use app::support::digest::sha256;
use laravel::ai::{self, TranscriptionSegment};
use laravel::http::client;
use laravel::model::create;
use laravel::prelude::ToSpan;
use laravel::queue;
use laravel::storage;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn sample_wav_bytes() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(64);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&56u32.to_le_bytes());
    bytes.extend_from_slice(b"WAVE");
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&[1, 0, 1, 0, 0x80, 0x3E, 0, 0, 0, 0x7D, 0, 0, 2, 0, 16, 0]);
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&20u32.to_le_bytes());
    bytes.extend_from_slice(&[0x11; 20]);
    bytes
}

async fn configure_speech(app: &Application, admin: &User, provider: &str, model: &str) -> laravel::Result<()> {
    let _lists = client::fake();
    app.put(route!(ai_connections::update, provider)?)
        .from("/")
        .acting_as(admin)
        .form([("api_key", "sk-voice-stage4-test")])
        .await
        .assert_redirect_back_without_errors();
    app.put(route!(admin_ai_handler::update, "speech_primary")?)
        .from("/")
        .acting_as(admin)
        .form([("provider", provider), ("model", model)])
        .await
        .assert_redirect_back_without_errors();
    assert!(
        settings_actions::update(admin, "ai.enabled", &json!(true))
            .await?
            .is_ok()
    );
    Ok(())
}

#[laravel::test]
async fn voice_b02_resumable_upload_validation_conflicts_magic_bytes_and_idempotent_commit(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake(VOICE_DISK)?;
    let jobs = queue::fake();

    let admin = User::factory().admin().create().await?;
    let recorder = User::factory().create().await?;
    let other = User::factory().create().await?;

    // AI-B01: voice endpoints return 404 while AI is disabled, and Inertia pages omit `messages.voice`.
    app.get("/")
        .acting_as(&recorder)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("ai_enabled", false)
        .missing("messages.voice");

    app.get(route!(voice_upload_limits::show)?)
        .acting_as(&recorder)
        .await
        .assert_not_found();

    configure_speech(&app, &admin, "openai", "gpt-4o-mini-transcribe").await?;

    // VOICE-B01: once AI is enabled, every shell page receives `messages.voice` for VoiceCaptureSheet.
    app.get("/")
        .acting_as(&recorder)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("ai_enabled", true)
        .has("messages.voice.title");

    // Limits endpoint reports server caps and speech destination.
    let limits: Value = app
        .get(route!(voice_upload_limits::show)?)
        .acting_as(&recorder)
        .await
        .assert_ok()
        .json();
    assert_eq!(limits["max_bytes"], 25 * 1024 * 1024);
    assert_eq!(limits["max_duration_seconds"], 900);
    assert_eq!(limits["speech_configured"], true);

    // Open an upload session with an idempotency key; repeated open returns the same upload_id.
    let wav = sample_wav_bytes();
    let split = wav.len() / 2;
    let chunk0 = &wav[..split];
    let chunk1 = &wav[split..];

    let opened: Value = app
        .post(route!(voice_uploads::store)?)
        .acting_as(&recorder)
        .json(json!({
            "idempotency_key": "draft-idem-1",
            "mode": "meeting",
            "declared_mime": "audio/wav",
            "filename": "briefing.wav",
            "expected_bytes": wav.len(),
            "duration_seconds": 12,
            "diarize": true
        }))
        .await
        .assert_ok()
        .json();
    let upload_id = opened["upload_id"].as_str().expect("upload_id").to_owned();

    let reopened: Value = app
        .post(route!(voice_uploads::store)?)
        .acting_as(&recorder)
        .json(json!({
            "idempotency_key": "draft-idem-1",
            "mode": "meeting",
            "declared_mime": "audio/wav"
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(reopened["upload_id"], upload_id);

    // Non-owner and workspace admin cannot inspect or upload chunks into another member's upload (404).
    app.get(format!("/api/v1/voice-uploads/{upload_id}"))
        .acting_as(&other)
        .await
        .assert_not_found();
    app.get(format!("/api/v1/voice-uploads/{upload_id}"))
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.put(format!("/api/v1/voice-uploads/{upload_id}/chunks/0"))
        .acting_as(&other)
        .header("content-type", "application/octet-stream")
        .header("x-chunk-sha256", sha256(chunk0))
        .body(chunk0.to_vec())
        .await
        .assert_not_found();

    // Bad SHA-256 and out-of-range chunk sequence (`seq >= MAX_VOICE_CHUNKS`) rejected with 422.
    app.put(format!("/api/v1/voice-uploads/{upload_id}/chunks/512"))
        .acting_as(&recorder)
        .header("accept", "application/json")
        .header("content-type", "application/octet-stream")
        .header("x-chunk-sha256", sha256(chunk0))
        .body(chunk0.to_vec())
        .await
        .assert_unprocessable();

    app.put(format!("/api/v1/voice-uploads/{upload_id}/chunks/0"))
        .acting_as(&recorder)
        .header("accept", "application/json")
        .header("content-type", "application/octet-stream")
        .header("x-chunk-sha256", "0".repeat(64))
        .body(chunk0.to_vec())
        .await
        .assert_unprocessable();

    // Upload chunk 1 first, then chunk 0 (out-of-order resume).
    let after1: Value = app
        .put(format!("/api/v1/voice-uploads/{upload_id}/chunks/1"))
        .acting_as(&recorder)
        .header("content-type", "application/octet-stream")
        .header("x-chunk-sha256", sha256(chunk1))
        .body(chunk1.to_vec())
        .await
        .assert_ok()
        .json();
    assert_eq!(after1["received_sequences"], json!([1]));

    // Committing while chunk 0 is missing fails with 422.
    app.post(format!("/api/v1/voice-uploads/{upload_id}/commit"))
        .acting_as(&recorder)
        .json(json!({ "expected_chunks": 2, "sha256": sha256(&wav) }))
        .await
        .assert_unprocessable();

    // Identical retry of chunk 1 is idempotent; conflicting bytes for seq 1 returns 409 Conflict.
    app.put(format!("/api/v1/voice-uploads/{upload_id}/chunks/1"))
        .acting_as(&recorder)
        .header("content-type", "application/octet-stream")
        .header("x-chunk-sha256", sha256(chunk1))
        .body(chunk1.to_vec())
        .await
        .assert_ok();

    let tampered = vec![0xFF; chunk1.len()];
    app.put(format!("/api/v1/voice-uploads/{upload_id}/chunks/1"))
        .acting_as(&recorder)
        .header("content-type", "application/octet-stream")
        .header("x-chunk-sha256", sha256(&tampered))
        .body(tampered)
        .await
        .assert_status(409);

    // Upload chunk 0 and verify status reports [0, 1].
    app.put(format!("/api/v1/voice-uploads/{upload_id}/chunks/0"))
        .acting_as(&recorder)
        .header("content-type", "application/octet-stream")
        .header("x-chunk-sha256", sha256(chunk0))
        .body(chunk0.to_vec())
        .await
        .assert_ok();

    let status: Value = app
        .get(format!("/api/v1/voice-uploads/{upload_id}"))
        .acting_as(&recorder)
        .await
        .assert_ok()
        .json();
    assert_eq!(status["received_sequences"], json!([0, 1]));

    // Wrong whole-recording SHA-256 fails with 422.
    app.post(format!("/api/v1/voice-uploads/{upload_id}/commit"))
        .acting_as(&recorder)
        .json(json!({ "expected_chunks": 2, "sha256": "a".repeat(64) }))
        .await
        .assert_unprocessable();

    // Valid commit succeeds, stores audio on private disk, removes staging chunks, and dispatches job once.
    let committed: Value = app
        .post(format!("/api/v1/voice-uploads/{upload_id}/commit"))
        .acting_as(&recorder)
        .json(json!({
            "expected_chunks": 2,
            "sha256": sha256(&wav),
            "duration_seconds": 12
        }))
        .await
        .assert_ok()
        .json();
    let capture_id: Uuid = committed["id"].as_str().expect("capture id").parse()?;
    assert_eq!(committed["status"], "pending_transcription");
    assert_eq!(committed["has_audio"], true);

    let capture = VoiceCapture::find_or_fail(capture_id).await?;
    disk.assert_exists(capture.audio_path.as_deref().expect("audio path"))
        .await;
    disk.assert_missing(&format!("uploads/{upload_id}/000000.part")).await;
    jobs.assert_pushed_where::<TranscribeVoiceCapture>(|pushed| {
        pushed.job().capture_id == capture_id && pushed.job().generation == 1
    });

    // Replayed commit is idempotent and does NOT dispatch a second transcription job.
    let replayed: Value = app
        .post(format!("/api/v1/voice-uploads/{upload_id}/commit"))
        .acting_as(&recorder)
        .json(json!({
            "expected_chunks": 2,
            "sha256": sha256(&wav),
            "duration_seconds": 12
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(replayed["id"], committed["id"]);
    jobs.assert_pushed_times::<TranscribeVoiceCapture>(1);

    // Malformed non-audio file claiming to be audio/webm is rejected by magic-byte check on commit.
    let fake_opened: Value = app
        .post(route!(voice_uploads::store)?)
        .acting_as(&recorder)
        .json(json!({ "declared_mime": "audio/webm" }))
        .await
        .assert_ok()
        .json();
    let fake_id = fake_opened["upload_id"].as_str().expect("fake id");
    let not_audio = b"<html><script>alert(1)</script></html>";
    app.put(format!("/api/v1/voice-uploads/{fake_id}/chunks/0"))
        .acting_as(&recorder)
        .header("content-type", "application/octet-stream")
        .header("x-chunk-sha256", sha256(not_audio))
        .body(not_audio.to_vec())
        .await
        .assert_ok();
    app.post(format!("/api/v1/voice-uploads/{fake_id}/commit"))
        .acting_as(&recorder)
        .json(json!({ "expected_chunks": 1, "sha256": sha256(not_audio) }))
        .await
        .assert_unprocessable();

    // Abandon deletes staged chunks and marks upload abandoned.
    app.delete(format!("/api/v1/voice-uploads/{fake_id}"))
        .acting_as(&recorder)
        .await
        .assert_no_content();
    disk.assert_missing(&format!("uploads/{fake_id}/000000.part")).await;

    // Reopening an expired `open` upload with the same idempotency_key expires the stale row and opens a fresh session.
    let stale_upload = create!(VoiceUpload {
        owner_id: recorder.id,
        idempotency_key: "expired-key-1".to_owned(),
        declared_mime: "audio/wav".to_owned(),
        expires_at: laravel::time::Timestamp::from(laravel::now().minus(2.hours())),
    })
    .await?;
    let fresh_opened: Value = app
        .post(route!(voice_uploads::store)?)
        .acting_as(&recorder)
        .json(json!({
            "idempotency_key": "expired-key-1",
            "declared_mime": "audio/wav"
        }))
        .await
        .assert_ok()
        .json();
    assert_ne!(fresh_opened["upload_id"], stale_upload.id.to_string());
    assert_eq!(
        VoiceUpload::find_or_fail(stale_upload.id).await?.status,
        VoiceUploadStatus::Expired
    );

    Ok(())
}

#[laravel::test]
async fn voice_b03_b04_transcribe_job_persists_coalesced_segments_diarizes_and_fences_stale_runs(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake(VOICE_DISK)?;
    let admin = User::factory().admin().create().await?;
    let recorder = User::factory().create().await?;
    configure_speech(&app, &admin, "openai", "gpt-4o-mini-transcribe").await?;

    let wav = sample_wav_bytes();
    let audio_path = format!("captures/{}.wav", laravel::str::uuid7());
    let capture = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        status: VoiceCaptureStatus::PendingTranscription,
        diarize: true,
        audio_path: audio_path.clone(),
        audio_mime: "audio/wav".to_owned(),
        audio_bytes: wav.len() as i64,
        audio_sha256: sha256(&wav),
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    disk.put(&audio_path, wav).await?;

    // Stale generation message is ignored with zero provider calls.
    let stale_fake = ai::fake_transcriptions().prevent_stray_transcriptions();
    TranscribeVoiceCapture {
        capture_id: capture.id,
        generation: capture.attempt_generation + 99,
    }
    .handle()
    .await?;
    stale_fake.assert_nothing_generated();

    // Active generation switches OpenAI model to gpt-4o-transcribe-diarize, omits forced language,
    // and coalesces consecutive same-speaker word-level segments within 1.5s gap.
    let fake = ai::fake_transcriptions()
        .reply_segments(
            "مرحبا Ali، نعتمد الخطة غدًا.",
            [
                TranscriptionSegment::new("مرحبا", "speaker_0", 0.0, 0.4),
                TranscriptionSegment::new("Ali،", "speaker_0", 0.5, 0.9),
                TranscriptionSegment::new("نعتمد الخطة غدًا.", "speaker_1", 1.1, 2.5),
            ],
        )
        .prevent_stray_transcriptions();

    let jobs = queue::fake();
    TranscribeVoiceCapture {
        capture_id: capture.id,
        generation: capture.attempt_generation,
    }
    .handle()
    .await?;

    jobs.assert_pushed::<PlanVoiceCapture>();
    drop(jobs);

    fake.assert_generated(|req| {
        req.model == "gpt-4o-transcribe-diarize" && req.language.is_none() && req.is_diarized()
    });
    fake.assert_generated_times(1);

    let updated = VoiceCapture::find_or_fail(capture.id).await?;
    assert_eq!(updated.status, VoiceCaptureStatus::Transcribed);
    assert_eq!(updated.transcript.as_deref(), Some("مرحبا Ali، نعتمد الخطة غدًا."));
    let segments = updated.transcript_segments.expect("segments").0;
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[0].speaker.as_deref(), Some("speaker_0"));
    assert_eq!(segments[0].text, "مرحبا Ali،");
    assert_eq!(segments[1].speaker.as_deref(), Some("speaker_1"));

    // Verify OpenAI diarization recorded the actual diarize model and billed at 6_000 micros/min ($0.006/min)
    // for imported audio (`duration_seconds == 0` reserves the 15-min cap and settles to actual/fallback seconds).
    let run = AiRun::find_or_fail(updated.active_run_id.expect("active_run_id")).await?;
    assert_eq!(run.model, "gpt-4o-transcribe-diarize");
    assert_eq!(run.actual_micros, 90_000); // 900s = 15 min * 6_000 micros/min

    // VOICE-B03: duplicate job delivery while a capture is already `Transcribing` is fenced (zero provider calls).
    let in_flight = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        status: VoiceCaptureStatus::Transcribing,
        audio_path: format!("captures/{}.wav", laravel::str::uuid7()),
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    let dup_fake = ai::fake_transcriptions().prevent_stray_transcriptions();
    TranscribeVoiceCapture {
        capture_id: in_flight.id,
        generation: in_flight.attempt_generation,
    }
    .handle()
    .await?;
    dup_fake.assert_nothing_generated();

    // AI-B03: switching from one external provider (OpenAI) to another (ElevenLabs) refuses queued work
    // and requires explicit confirmation on retry.
    configure_speech(&app, &admin, "elevenlabs", "scribe_v2").await?;
    let changed_path = format!("captures/{}.wav", laravel::str::uuid7());
    let changed_capture = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        status: VoiceCaptureStatus::PendingTranscription,
        audio_path: changed_path.clone(),
        audio_mime: "audio/wav".to_owned(),
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    disk.put(&changed_path, sample_wav_bytes()).await?;
    let consent_fake = ai::fake_transcriptions().prevent_stray_transcriptions();
    TranscribeVoiceCapture {
        capture_id: changed_capture.id,
        generation: changed_capture.attempt_generation,
    }
    .handle()
    .await?;
    consent_fake.assert_nothing_generated();
    let refused_capture = VoiceCapture::find_or_fail(changed_capture.id).await?;
    assert_eq!(refused_capture.status, VoiceCaptureStatus::Failed);
    assert_eq!(refused_capture.error_code.as_deref(), Some("destination_changed"));

    // Unconfirmed retry fails with destination_changed; confirmed retry queues generation + 1.
    app.post(route!(voice_capture_retries::store, &refused_capture)?)
        .acting_as(&recorder)
        .json(json!({ "confirm_destination_change": false }))
        .await
        .assert_unprocessable();

    let retry_jobs = queue::fake();
    app.post(route!(voice_capture_retries::store, &refused_capture)?)
        .acting_as(&recorder)
        .json(json!({ "confirm_destination_change": true }))
        .await
        .assert_ok();
    retry_jobs.assert_pushed_where::<TranscribeVoiceCapture>(|pushed| {
        pushed.job().capture_id == refused_capture.id && pushed.job().generation == 2
    });

    // VOICE-B04: manual retry is blocked while an uncertain run is still unreconciled.
    let uncertain_run = create!(AiRun {
        actor_id: recorder.id,
        capability: "voice_transcribe".to_owned(),
        source_type: "voice_capture".to_owned(),
        source_id: refused_capture.id,
        generation: 2,
        provider: "elevenlabs".to_owned(),
        model: "scribe_v2".to_owned(),
        destination_kind: "external".to_owned(),
        destination_label: "api.elevenlabs.io".to_owned(),
        status: AiRun::STATUS_UNCERTAIN.to_owned(),
        budget_month: "2026-12".to_owned(),
    })
    .await?;
    let uncertain_capture = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        status: VoiceCaptureStatus::Failed,
        active_run_id: uncertain_run.id,
        audio_path: changed_path,
        approved_destination_label: "api.elevenlabs.io".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    app.post(route!(voice_capture_retries::store, &uncertain_capture)?)
        .acting_as(&recorder)
        .json(json!({ "confirm_destination_change": false }))
        .await
        .assert_unprocessable();

    // VOICE-B03: reconcile_undispatched recovers committed captures stuck without dispatched_at.
    let jobs = queue::fake();
    let stuck_path = format!("captures/{}.wav", laravel::str::uuid7());
    let stuck = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        status: VoiceCaptureStatus::PendingTranscription,
        audio_path: stuck_path,
        dispatched_at: None::<laravel::time::Timestamp>,
    })
    .await?;
    app.travel(2.minutes());
    ReconcileVoiceCaptures.handle().await?;
    jobs.assert_pushed_where::<TranscribeVoiceCapture>(|pushed| pushed.job().capture_id == stuck.id);

    // VOICE-B04: if AI is disabled before worker runs, job cancels with zero provider calls.
    assert!(
        settings_actions::update(&admin, "ai.enabled", &json!(false))
            .await?
            .is_ok()
    );
    let disabled_fake = ai::fake_transcriptions().prevent_stray_transcriptions();
    TranscribeVoiceCapture {
        capture_id: stuck.id,
        generation: stuck.attempt_generation,
    }
    .handle()
    .await?;
    disabled_fake.assert_nothing_generated();
    let cancelled = VoiceCapture::find_or_fail(stuck.id).await?;
    assert_eq!(cancelled.status, VoiceCaptureStatus::Cancelled);
    assert_eq!(cancelled.error_code.as_deref(), Some("ai_disabled"));

    Ok(())
}

#[laravel::test]
async fn voice_b05_b06_private_audio_retention_modes_and_strict_owner_isolation(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake(VOICE_DISK)?;
    let admin = User::factory().admin().create().await?;
    let recorder = User::factory().create().await?;
    let colleague = User::factory().create().await?;
    configure_speech(&app, &admin, "openai", "gpt-4o-mini-transcribe").await?;

    let wav = sample_wav_bytes();
    let audio_path = format!("captures/{}.wav", laravel::str::uuid7());
    let capture = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        status: VoiceCaptureStatus::Transcribed,
        audio_path: audio_path.clone(),
        audio_mime: "audio/wav".to_owned(),
        audio_bytes: wav.len() as i64,
        audio_sha256: sha256(&wav),
        transcript: "Private executive note.".to_owned(),
        transcribed_at: laravel::time::Timestamp::from(laravel::now()),
        audio_expires_at: laravel::time::Timestamp::from(laravel::now().plus(7.days())),
        transcript_expires_at: laravel::time::Timestamp::from(laravel::now().plus(7.days())),
    })
    .await?;
    disk.put(&audio_path, wav.clone()).await?;

    // VOICE-B06: non-owner AND workspace admin receive 404 on capture, audio, and retry.
    for intruder in [&colleague, &admin] {
        app.get(route!(voice_captures_handler::show, &capture)?)
            .acting_as(intruder)
            .await
            .assert_not_found();
        app.get(route!(voice_capture_audio::show, &capture)?)
            .acting_as(intruder)
            .await
            .assert_not_found();
        app.post(route!(voice_capture_retries::store, &capture)?)
            .acting_as(intruder)
            .json(json!({}))
            .await
            .assert_not_found();
    }

    // Recorder can read capture and stream private audio with private, no-store cache headers.
    let view: Value = app
        .get(route!(voice_captures_handler::show, &capture)?)
        .acting_as(&recorder)
        .await
        .assert_ok()
        .json();
    assert_eq!(view["transcript"], "Private executive note.");
    assert_eq!(view["has_audio"], true);

    let audio_res = app
        .get(route!(voice_capture_audio::show, &capture)?)
        .acting_as(&recorder)
        .await;
    audio_res.assert_ok();
    assert!(
        audio_res
            .header("cache-control")
            .unwrap_or_default()
            .contains("no-store")
    );

    // VOICE-B06: workspace /admin/export ZIP archive never includes voice_captures or voice_uploads.
    let export_res = app.get(route!(exports::show)?).acting_as(&admin).await;
    export_res.assert_ok();
    let archive = zip::ZipArchive::new(std::io::Cursor::new(export_res.bytes()))?;
    let entry_names: Vec<String> = archive
        .file_names()
        .map(|name| name.map(|cow| cow.into_owned()))
        .collect::<Result<_, _>>()?;
    assert!(entry_names.iter().any(|name| name == "users.json"));
    assert!(!entry_names.iter().any(|name| name.contains("voice")));

    // VOICE-B05: `after_transcription` deletes audio immediately when transcription completes.
    assert!(
        settings_actions::update(&admin, "ai.voice_retention_mode", &json!("after_transcription"))
            .await?
            .is_ok()
    );
    let immediate_path = format!("captures/{}.wav", laravel::str::uuid7());
    let immediate = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        status: VoiceCaptureStatus::PendingTranscription,
        audio_path: immediate_path.clone(),
        audio_mime: "audio/wav".to_owned(),
        audio_bytes: wav.len() as i64,
        audio_sha256: sha256(&wav),
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    disk.put(&immediate_path, wav.clone()).await?;
    let _fake = ai::fake_transcriptions().reply("Immediate deletion test.");
    TranscribeVoiceCapture {
        capture_id: immediate.id,
        generation: immediate.attempt_generation,
    }
    .handle()
    .await?;
    disk.assert_missing(&immediate_path).await;
    app.get(route!(voice_capture_audio::show, &immediate)?)
        .acting_as(&recorder)
        .await
        .assert_not_found();

    // VOICE-B05 + VOICE-B07: retention purge continues while AI is disabled, respecting indefinite audio mode.
    assert!(
        settings_actions::update(&admin, "ai.voice_retention_mode", &json!("indefinite"))
            .await?
            .is_ok()
    );
    let kept_path = format!("captures/{}.wav", laravel::str::uuid7());
    let kept_audio = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        status: VoiceCaptureStatus::Transcribed,
        audio_path: kept_path.clone(),
        transcript: "Keep audio, expire transcript.".to_owned(),
        transcribed_at: laravel::time::Timestamp::from(laravel::now()),
        audio_expires_at: None::<laravel::time::Timestamp>,
        transcript_expires_at: laravel::time::Timestamp::from(laravel::now().plus(7.days())),
    })
    .await?;
    disk.put(&kept_path, wav).await?;

    // Turn AI off, time-travel 8 days, and run PurgeVoiceData.
    assert!(
        settings_actions::update(&admin, "ai.enabled", &json!(false))
            .await?
            .is_ok()
    );
    app.travel(8.days());
    PurgeVoiceData.handle().await?;

    // Original 7-day capture has both audio deleted and transcript scrubbed.
    disk.assert_missing(&audio_path).await;
    let purged = VoiceCapture::find_or_fail(capture.id).await?;
    assert_eq!(purged.status, VoiceCaptureStatus::Expired);
    assert!(purged.audio_path.is_none());
    assert!(purged.transcript.is_none());

    // Indefinite capture keeps its audio file while its private transcript expired after 7 days.
    disk.assert_exists(&kept_path).await;
    let kept_after = VoiceCapture::find_or_fail(kept_audio.id).await?;
    assert_eq!(kept_after.status, VoiceCaptureStatus::Expired);
    assert!(kept_after.transcript.is_none());
    assert!(kept_after.audio_path.is_some());

    Ok(())
}

#[laravel::test]
async fn voice_b07_backup_restore_cancels_pending_captures_fences_replayed_jobs_and_scrubs_expired_data(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake(VOICE_DISK)?;
    let admin = User::factory().admin().create().await?;
    let recorder = User::factory().create().await?;
    configure_speech(&app, &admin, "openai", "gpt-4o-mini-transcribe").await?;

    // Create an open upload, a pending capture, an expired capture, and an expired proposal.
    let open_upload = create!(VoiceUpload {
        owner_id: recorder.id,
        declared_mime: "audio/wav".to_owned(),
        expires_at: laravel::time::Timestamp::from(laravel::now().plus(12.hours())),
    })
    .await?;

    let wav = sample_wav_bytes();
    let pending_path = format!("captures/{}.wav", laravel::str::uuid7());
    let pending_capture = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        status: VoiceCaptureStatus::PendingTranscription,
        attempt_generation: 1,
        audio_path: pending_path.clone(),
        audio_mime: "audio/wav".to_owned(),
        audio_bytes: wav.len() as i64,
        audio_sha256: sha256(&wav),
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    disk.put(&pending_path, wav).await?;

    let expired_capture = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        status: VoiceCaptureStatus::Transcribed,
        audio_path: format!("captures/{}.wav", laravel::str::uuid7()),
        transcript: "Should be scrubbed on restore.".to_owned(),
        audio_expires_at: laravel::time::Timestamp::from(laravel::now().minus(1.hours())),
        transcript_expires_at: laravel::time::Timestamp::from(laravel::now().minus(1.hours())),
    })
    .await?;

    let run = create!(AiRun {
        actor_id: recorder.id,
        capability: "voice_plan".to_owned(),
        source_type: "voice_capture".to_owned(),
        source_id: pending_capture.id,
        source_revision: 1,
        generation: 1,
        provider: "openai".to_owned(),
        model: "gpt-4o-mini".to_owned(),
        destination_kind: "external".to_owned(),
        destination_label: "api.openai.com".to_owned(),
        status: AiRun::STATUS_COMPLETED.to_owned(),
        budget_month: "2026-12".to_owned(),
    })
    .await?;

    let expired_proposal = create!(AiProposal::factory() {
        run_id: run.id,
        owner_id: recorder.id,
        kind: ProposalKind::CreateTask,
        status: ProposalStatus::Pending,
        expires_at: laravel::time::Timestamp::from(laravel::now().minus(1.hours())),
    })
    .await?;

    // Run backup:restore post-restore SQL hook.
    laravel::db::default_connection()?
        .query(backups::CANCEL_PENDING_AI_RUNS)
        .statement()
        .await?;

    // Open upload expired, pending capture cancelled + attempt_generation bumped, expired data scrubbed.
    assert_eq!(
        VoiceUpload::find_or_fail(open_upload.id).await?.status,
        VoiceUploadStatus::Expired
    );

    let pending_after = VoiceCapture::find_or_fail(pending_capture.id).await?;
    assert_eq!(pending_after.status, VoiceCaptureStatus::Cancelled);
    assert_eq!(pending_after.error_code.as_deref(), Some("restored"));
    assert_eq!(pending_after.attempt_generation, 2);

    let expired_after = VoiceCapture::find_or_fail(expired_capture.id).await?;
    assert_eq!(expired_after.status, VoiceCaptureStatus::Expired);
    assert!(expired_after.audio_path.is_none());
    assert!(expired_after.transcript.is_none());

    let proposal_after = AiProposal::find_or_fail(expired_proposal.id).await?;
    assert_eq!(proposal_after.status, ProposalStatus::Expired);

    // Replaying the old queued message with generation 1 makes ZERO provider calls even while AI is on.
    let fake = ai::fake_transcriptions().prevent_stray_transcriptions();
    TranscribeVoiceCapture {
        capture_id: pending_capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    fake.assert_nothing_generated();

    // Ensure voice_captures helper purge is also idempotent after restore.
    let report = voice_captures::purge_expired().await?;
    assert_eq!(report.expired_uploads, 0);

    Ok(())
}
