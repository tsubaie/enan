use app::actions::proposals::ProposalCard;
use app::actions::{backups, notifications as notifications_actions, settings as settings_actions, voice_captures};
use app::ai::agents::{
    PlannedVoiceComment, PlannedVoiceDecision, PlannedVoiceKpiReading, PlannedVoiceNote, PlannedVoiceTask,
    VoicePlanOutput, VoicePlannerAgent,
};
use app::config::filesystems::VOICE_DISK;
use app::http::handlers::{
    ai_connections, ai_proposal_commits, ai_proposals, ai_settings as admin_ai_handler, notes as notes_handler,
    voice_capture_audio, voice_capture_plans, voice_capture_retries, voice_captures as voice_captures_handler,
    voice_inbox, voice_uploads,
};
use app::jobs::{PlanVoiceCapture, ReconcileVoiceCaptures, TranscribeVoiceCapture};
use app::models::{
    AccessScope, AiProposal, Comment, Committee, CommitteeDecision, CommitteeStatus, Kpi, KpiReading, Note,
    Notification, NotificationKind, Person, ProposalKind, ProposalStatus, Task, TranscriptSegment, Unit, User,
    VoiceCapture, VoiceCaptureMode, VoiceCaptureStatus,
};
use laravel::ai::{self, Agent};
use laravel::db::{self, Json, Vector, values};
use laravel::http::client;
use laravel::model::create;
use laravel::prelude::ToSpan;
use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;
use serde_json::{Value, json};

use crate::search::{basis_vec, enable_semantic_search};

async fn configure_ai_voice_and_text(app: &Application, admin: &User) -> laravel::Result<()> {
    let _lists = client::fake();
    app.put(route!(ai_connections::update, "openai")?)
        .from("/")
        .acting_as(admin)
        .form([("api_key", "sk-voice-stage5-test")])
        .await
        .assert_redirect_back_without_errors();
    app.put(route!(admin_ai_handler::update, "text_primary")?)
        .from("/")
        .acting_as(admin)
        .form([("provider", "openai"), ("model", "gpt-5-mini")])
        .await
        .assert_redirect_back_without_errors();
    app.put(route!(admin_ai_handler::update, "speech_primary")?)
        .from("/")
        .acting_as(admin)
        .form([("provider", "openai"), ("model", "gpt-4o-mini-transcribe")])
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
async fn voice_b08_recording_time_timezone_anchoring_uncertain_dates_and_modes(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake(VOICE_DISK)?;
    let admin = User::factory().admin().create().await?;
    let recorder = User::factory().create().await?;
    let sara = Person::factory().named("سارة القحطاني").assignable().create().await?;
    let finance_committee = Committee::factory().named("لجنة التحول الرقمي").create().await?;

    // AI-B01: /voice inbox is 404 while AI is disabled.
    app.get(route!(voice_inbox::index)?)
        .acting_as(&recorder)
        .await
        .assert_not_found();

    configure_ai_voice_and_text(&app, &admin).await?;
    assert!(
        settings_actions::update(&admin, "workspace.timezone", &json!("Asia/Riyadh"))
            .await?
            .is_ok()
    );

    // 1. Transcription chains PlanVoiceCapture for non-transcript modes.
    let audio_path = format!("voice/{}/clip-1.wav", recorder.id);
    disk.put(&audio_path, b"RIFF0000WAVEfmt ").await?;

    // 2026-12-23T22:30:00Z is 2026-12-24 01:30 in Asia/Riyadh (next day across midnight).
    let across_midnight: Timestamp = "2026-12-23T22:30:00Z".parse()?;
    let capture = create!(VoiceCapture::factory() {
        owner_id: recorder.id,
        mode: VoiceCaptureMode::Meeting,
        status: VoiceCaptureStatus::PendingTranscription,
        audio_path: audio_path.clone(),
        audio_mime: "audio/wav".to_owned(),
        captured_at: across_midnight,
        captured_at_uncertain: false,
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;

    let transcript_text = "اجتماع Q4 Budget: سارة القحطاني ترسل التقرير قبل الأربعاء بقيمة 2.4M SAR.";
    let _stt = ai::fake_transcriptions().reply(transcript_text);
    let jobs = queue::fake();

    TranscribeVoiceCapture {
        capture_id: capture.id,
        generation: 1,
    }
    .handle()
    .await?;

    let after_stt = VoiceCapture::find_or_fail(capture.id).await?;
    assert_eq!(after_stt.status, VoiceCaptureStatus::Transcribed);
    assert_eq!(after_stt.transcript.as_deref(), Some(transcript_text));
    jobs.assert_pushed::<PlanVoiceCapture>();
    drop(jobs);

    // 2. PlanVoiceCapture grounds a parent CreateNote + linked CreateTask using recording timezone and emits private voice.ready.
    let fake_planner = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            note: Some(PlannedVoiceNote {
                title: "ملخص اجتماع Q4 Budget".to_owned(),
                content: "مناقشة ميزانية 2.4M SAR مع سارة القحطاني.".to_owned(),
                note_date: None, // Defaults to capture_local_date (2026-12-24 in Asia/Riyadh)
                committee_name: Some("لجنة التحول الرقمي".to_owned()),
                committee_id: None,
                tags: vec!["Finance".to_owned(), "Q4".to_owned()],
                source_quote: "اجتماع Q4 Budget".to_owned(),
                evidence_timestamp_seconds: Some(4.0),
            }),
            tasks: vec![PlannedVoiceTask {
                title: "إرسال تقرير ميزانية 2.4M SAR".to_owned(),
                description: Some("قبل الأربعاء".to_owned()),
                owner_name: Some("سارة القحطاني".to_owned()),
                owner_id: Some(sara.id.to_string()),
                due_date: Some("2026-12-30".to_owned()),
                priority: None,
                link_to_note: true,
                source_quote: "سارة القحطاني ترسل التقرير قبل الأربعاء".to_owned(),
                evidence_timestamp_seconds: Some(12.5),
                date_unclear: false,
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();

    PlanVoiceCapture {
        capture_id: capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_planner);

    let ready = VoiceCapture::find_or_fail(capture.id).await?;
    assert_eq!(ready.status, VoiceCaptureStatus::Ready);

    let proposals = AiProposal::query()
        .filter(AiProposal::for_source(
            recorder.id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            capture.id,
        ))
        .order_by(AiProposal::position)
        .get()
        .await?;
    assert_eq!(proposals.len(), 2);
    assert_eq!(proposals[0].kind, ProposalKind::CreateNote);
    assert_eq!(proposals[0].payload.0["note_date"], json!("2026-12-24"));
    assert_eq!(
        proposals[0].payload.0["committee_id"],
        json!(finance_committee.id.to_string())
    );
    assert_eq!(proposals[0].payload.0["tags"], json!(["Finance", "Q4"]));
    assert_eq!(proposals[1].kind, ProposalKind::CreateTask);
    assert_eq!(proposals[1].depends_on_id, Some(proposals[0].id));
    assert_eq!(proposals[1].payload.0["owner_id"], json!(sara.id.to_string()));
    assert_eq!(
        proposals[1].payload.0["committee_id"],
        json!(finance_committee.id.to_string())
    );
    assert_eq!(proposals[1].payload.0["evidence_timestamp_seconds"], json!(12.5));

    // VOICE-B06/B09: voice.ready notification goes strictly to recorder with zero transcript leak.
    let notice = Notification::query()
        .filter(Notification::user_id.eq(recorder.id) & Notification::kind.eq(NotificationKind::VoiceReady))
        .first()
        .await?
        .expect("voice.ready notification created");
    assert_eq!(notice.subject_id, capture.id);

    let preview = app::actions::notifications::preview(&recorder).await?;
    let ready_line = preview
        .iter()
        .find(|line| line.id == notice.id)
        .expect("voice.ready visible to recorder");
    assert!(!ready_line.title.contains("2.4M SAR"));
    assert!(!ready_line.title.contains("سارة"));
    assert!(
        Notification::query()
            .filter(Notification::user_id.eq(admin.id) & Notification::kind.eq(NotificationKind::VoiceReady))
            .count()
            .await?
            == 0
    );

    // 3. Uncertain imported date strips unverified relative due dates and adds unclear_date warning.
    let uncertain = create!(VoiceCapture::factory().transcribed("Submit board memo tomorrow") {
        owner_id: recorder.id,
        mode: VoiceCaptureMode::Task,
        captured_at: across_midnight,
        captured_at_uncertain: true,
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;

    let fake_uncertain = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            note: Some(PlannedVoiceNote {
                title: "Ignored because Task mode".to_owned(),
                content: "Body".to_owned(),
                note_date: None,
                tags: vec![],
                source_quote: "Submit board memo".to_owned(),
                evidence_timestamp_seconds: None,
                ..Default::default()
            }),
            tasks: vec![PlannedVoiceTask {
                title: "Submit board memo".to_owned(),
                description: None,
                owner_name: None,
                owner_id: None,
                due_date: Some("2026-12-25".to_owned()),
                priority: None,
                link_to_note: false,
                source_quote: "Submit board memo tomorrow".to_owned(),
                evidence_timestamp_seconds: None,
                date_unclear: false,
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();

    PlanVoiceCapture {
        capture_id: uncertain.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_uncertain);

    let uncertain_proposals = AiProposal::query()
        .filter(AiProposal::for_source(
            recorder.id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            uncertain.id,
        ))
        .get()
        .await?;
    assert_eq!(uncertain_proposals.len(), 1);
    assert_eq!(uncertain_proposals[0].kind, ProposalKind::CreateTask);
    assert!(uncertain_proposals[0].payload.0["due_date"].is_null());
    assert!(
        uncertain_proposals[0]
            .warnings
            .0
            .iter()
            .any(|w| w.code == "unclear_date")
    );

    // 4. Transcript-only mode completes directly without any text LLM call.
    let transcript_only = create!(VoiceCapture::factory().transcribed("Raw dictation only") {
        owner_id: recorder.id,
        mode: VoiceCaptureMode::Transcript,
        captured_at: across_midnight,
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    let _no_llm = VoicePlannerAgent::fake().prevent_stray_prompts();
    PlanVoiceCapture {
        capture_id: transcript_only.id,
        generation: 1,
    }
    .handle()
    .await?;
    assert_eq!(
        VoiceCapture::find_or_fail(transcript_only.id).await?.status,
        VoiceCaptureStatus::Ready
    );

    Ok(())
}

#[laravel::test]
async fn voice_b09_partial_approval_redraft_without_retranscription_audio_deletion_and_private_isolation(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake(VOICE_DISK)?;
    let admin = User::factory().admin().create().await?;
    let recorder = User::factory().scoped().create().await?;
    let teammate = User::factory().scoped().create().await?;
    let teammate_person = create!(Person::factory().named("Nora Salem").assignable() {
        user_id: teammate.id,
    })
    .await?;

    configure_ai_voice_and_text(&app, &admin).await?;

    let audio_path = format!("voice/{}/review.wav", recorder.id);
    disk.put(&audio_path, b"RIFF0000WAVEfmt ").await?;

    let capture = create!(VoiceCapture::factory().transcribed("Board briefing with Nora Salem and follow-up for Ali") {
        owner_id: recorder.id,
        mode: VoiceCaptureMode::Auto,
        audio_path: audio_path.clone(),
        audio_mime: "audio/wav".to_owned(),
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;

    // Plan generation 1: 1 Note + 1 linked ready Task + 1 ambiguous Task.
    let fake_gen1 = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            note: Some(PlannedVoiceNote {
                title: "Executive Briefing".to_owned(),
                content: "Discussed targets with Nora Salem.".to_owned(),
                note_date: Some("2026-12-23".to_owned()),
                tags: vec!["Board".to_owned()],
                source_quote: "Board briefing with Nora Salem".to_owned(),
                evidence_timestamp_seconds: Some(1.0),
                ..Default::default()
            }),
            tasks: vec![
                PlannedVoiceTask {
                    title: "Send KPI deck to Nora".to_owned(),
                    description: None,
                    owner_name: Some("Nora Salem".to_owned()),
                    owner_id: Some(teammate_person.id.to_string()),
                    due_date: Some("2026-12-26".to_owned()),
                    priority: None,
                    link_to_note: true,
                    source_quote: "Board briefing with Nora Salem".to_owned(),
                    evidence_timestamp_seconds: Some(5.0),
                    date_unclear: false,
                    ..Default::default()
                },
                PlannedVoiceTask {
                    title: "Confirm schedule with Ali".to_owned(),
                    description: None,
                    owner_name: Some("Unknown Ali".to_owned()),
                    owner_id: None,
                    due_date: None,
                    priority: None,
                    link_to_note: true,
                    source_quote: "follow-up for Ali".to_owned(),
                    evidence_timestamp_seconds: Some(9.0),
                    date_unclear: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        })
        .prevent_stray_prompts();

    PlanVoiceCapture {
        capture_id: capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_gen1);

    // /voice Inertia page loads recorder's capture & proposals, and nav.voice reports 1 pending capture.
    app.get(route!(voice_inbox::index)?)
        .acting_as(&recorder)
        .await
        .assert_ok()
        .assert_inertia()
        .component("voice/Index")
        .equals("nav.voice", 1)
        .has("captures.0.proposals.2");

    let view: Value = app
        .get(route!(voice_captures_handler::show, &capture)?)
        .acting_as(&recorder)
        .await
        .assert_ok()
        .json();
    let gen1_proposals = view["proposals"].as_array().unwrap();
    assert_eq!(gen1_proposals.len(), 3);
    let note_prop_id = gen1_proposals[0]["id"].as_str().unwrap().to_owned();
    let ready_task_id = gen1_proposals[1]["id"].as_str().unwrap().to_owned();
    let ambiguous_task_id = gen1_proposals[2]["id"].as_str().unwrap().to_owned();
    let gen1_run_id = gen1_proposals[0]["run_id"].as_str().unwrap().to_owned();
    assert_eq!(gen1_proposals[2]["default_selected"], json!(false));

    // Partial approval: approve Note + ready Task, leave ambiguous Task pending.
    let commit_res: Value = app
        .post(route!(ai_proposal_commits::store)?)
        .acting_as(&recorder)
        .json(json!({
            "run_id": gen1_run_id,
            "items": [{ "id": note_prop_id }, { "id": ready_task_id }]
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(commit_res["committed"].as_array().unwrap().len(), 2);

    let created_note = Note::query()
        .filter(Note::title.eq("Executive Briefing"))
        .first()
        .await?
        .expect("voice note created");
    assert_eq!(created_note.tags.0, vec!["Board".to_owned()]);

    let created_task = Task::query()
        .filter(Task::title.eq("Send KPI deck to Nora"))
        .first()
        .await?
        .expect("linked task created");
    assert_eq!(created_task.source_note_id, Some(created_note.id));

    // Partially reviewed capture keeps audio retained until review completes (VOICE-B05, VOICE-B09).
    let partial = VoiceCapture::find_or_fail(capture.id).await?;
    assert_eq!(partial.status, VoiceCaptureStatus::PartiallyReviewed);
    assert!(partial.review_completed_at.is_none());
    assert!(disk.exists(&audio_path).await?);

    // VOICE-B06: sharing the created note with teammate grants ZERO access to private voice capture (404 for teammate & admin).
    app.patch(route!(notes_handler::update, &created_note)?)
        .acting_as(&recorder)
        .json(json!({
            "revision": created_note.revision,
            "content": "Discussed targets with @Nora Salem."
        }))
        .await
        .assert_redirect();
    assert!(
        created_note
            .people()
            .get()
            .await?
            .iter()
            .any(|person| person.id == teammate_person.id)
    );
    for outsider in [&teammate, &admin] {
        app.get(route!(voice_captures_handler::show, &capture)?)
            .acting_as(outsider)
            .await
            .assert_not_found();
        app.get(route!(voice_capture_audio::show, &capture)?)
            .acting_as(outsider)
            .await
            .assert_not_found();
        app.post(route!(voice_capture_plans::store, &capture)?)
            .acting_as(outsider)
            .json(json!({ "transcript": "Tampered" }))
            .await
            .assert_not_found();
    }

    // VOICE-B09: editing transcript & re-drafting queues PlanVoiceCapture ONLY (never re-transcribes audio)
    // and preserves already-approved gen-1 items while superseding only pending gen-1 items.
    let jobs = queue::fake();
    let redrafted: Value = app
        .post(route!(voice_capture_plans::store, &capture)?)
        .acting_as(&recorder)
        .json(json!({
            "transcript": "Follow up with Nora Salem on Friday about Q4 schedule.",
            "mode": "task"
        }))
        .await
        .assert_ok()
        .json();
    assert_eq!(redrafted["status"], json!("transcribed"));
    jobs.assert_pushed::<PlanVoiceCapture>();
    jobs.assert_not_pushed::<TranscribeVoiceCapture>();
    drop(jobs);

    let updated_capture = VoiceCapture::find_or_fail(capture.id).await?;
    assert_eq!(updated_capture.attempt_generation, 2);

    let fake_gen2 = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            note: None,
            tasks: vec![PlannedVoiceTask {
                title: "Confirm Friday Q4 schedule with Nora".to_owned(),
                description: None,
                owner_name: Some("Nora Salem".to_owned()),
                owner_id: Some(teammate_person.id.to_string()),
                due_date: Some("2026-12-25".to_owned()),
                priority: None,
                link_to_note: false,
                source_quote: "Follow up with Nora Salem on Friday".to_owned(),
                evidence_timestamp_seconds: Some(9.0),
                date_unclear: false,
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();

    PlanVoiceCapture {
        capture_id: capture.id,
        generation: 2,
    }
    .handle()
    .await?;
    drop(fake_gen2);

    // Gen-1 pending item is Superseded; Gen-1 approved items remain Approved and visible alongside Gen-2 pending item.
    assert_eq!(
        AiProposal::find_or_fail(ambiguous_task_id.parse::<laravel::str::Uuid>()?)
            .await?
            .status,
        ProposalStatus::Superseded
    );
    assert_eq!(
        AiProposal::find_or_fail(note_prop_id.parse::<laravel::str::Uuid>()?)
            .await?
            .status,
        ProposalStatus::Approved
    );

    let view_after_redraft: Value = app
        .get(route!(voice_captures_handler::show, &capture)?)
        .acting_as(&recorder)
        .await
        .assert_ok()
        .json();
    let cards = view_after_redraft["proposals"].as_array().unwrap();
    assert_eq!(cards.len(), 3); // 2 approved from gen 1 + 1 pending from gen 2
    let gen2_pending = cards
        .iter()
        .find(|card| card["status"] == json!("pending"))
        .expect("gen-2 pending card present");
    let gen2_pending_id = gen2_pending["id"].as_str().unwrap();

    // Dismissing the final pending item completes review and immediately deletes audio under review_or_days (VOICE-B05).
    app.delete(route!(ai_proposals::destroy, gen2_pending_id)?)
        .acting_as(&recorder)
        .await
        .assert_status(204);

    let completed = VoiceCapture::find_or_fail(capture.id).await?;
    assert_eq!(completed.status, VoiceCaptureStatus::Completed);
    assert!(completed.review_completed_at.is_some());
    assert!(completed.audio_deleted_at.is_some());
    assert!(!disk.exists(&audio_path).await?);
    assert_eq!(voice_captures::pending_count(recorder.id).await?, 0);

    // Completed captures are read-only receipts: editing or re-drafting is rejected (422).
    app.post(route!(voice_capture_plans::store, &capture)?)
        .acting_as(&recorder)
        .json(json!({ "transcript": "Try re-drafting completed capture" }))
        .await
        .assert_status(422);

    // Recorder can delete their private capture cleanly (204).
    app.delete(route!(voice_captures_handler::destroy, &capture)?)
        .acting_as(&recorder)
        .await
        .assert_status(204);
    assert!(VoiceCapture::find(capture.id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn voice_b03_b07_b09_edited_segments_stale_commit_retry_guard_reconcile_and_notifications(
    app: Application,
) -> laravel::Result<()> {
    let disk = storage::fake(VOICE_DISK)?;
    let admin = User::factory().admin().create().await?;
    let recorder = User::factory().create().await?;
    configure_ai_voice_and_text(&app, &admin).await?;

    // 1. Editing a transcript clears stale transcript_segments so PlanVoiceCapture uses the edited text,
    // and committing gen-1 proposals while capture is re-drafting (`Transcribed`) is rejected (422).
    let audio_path = format!("voice/{}/edit.wav", recorder.id);
    disk.put(&audio_path, b"RIFF0000WAVEfmt ").await?;
    let capture = create!(VoiceCapture::factory().transcribed("Wrong old name") {
        owner_id: recorder.id,
        mode: VoiceCaptureMode::Task,
        audio_path: audio_path.clone(),
        audio_mime: "audio/wav".to_owned(),
        transcript_segments: Json(vec![TranscriptSegment {
            speaker: None,
            start_seconds: 0.0,
            end_seconds: 3.0,
            text: "Wrong old name".to_owned(),
        }]),
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;

    let fake_gen1 = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            note: None,
            tasks: vec![PlannedVoiceTask {
                title: "Old task".to_owned(),
                description: None,
                owner_name: None,
                owner_id: None,
                due_date: None,
                priority: None,
                link_to_note: false,
                source_quote: "Wrong old name".to_owned(),
                evidence_timestamp_seconds: None,
                date_unclear: false,
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();
    PlanVoiceCapture {
        capture_id: capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_gen1);

    // Notification is unread while capture is Ready, and hidden when AI is disabled (AI-B01).
    assert_eq!(notifications_actions::unread_count(recorder.id, None).await?, 1);
    assert!(
        settings_actions::update(&admin, "ai.enabled", &json!(false))
            .await?
            .is_ok()
    );
    assert_eq!(notifications_actions::unread_count(recorder.id, None).await?, 0);
    assert!(
        settings_actions::update(&admin, "ai.enabled", &json!(true))
            .await?
            .is_ok()
    );
    assert_eq!(notifications_actions::unread_count(recorder.id, None).await?, 1);

    let gen1_prop = AiProposal::query()
        .filter(AiProposal::for_source(
            recorder.id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            capture.id,
        ))
        .first()
        .await?
        .expect("gen 1 proposal");

    // Edit transcript & re-draft -> clears stale segments and moves capture to Transcribed.
    let jobs = queue::fake();
    let redrafted: Value = app
        .post(route!(voice_capture_plans::store, &capture)?)
        .acting_as(&recorder)
        .json(json!({ "transcript": "Corrected executive name" }))
        .await
        .assert_ok()
        .json();
    assert_eq!(redrafted["segments"], json!([]));
    jobs.assert_pushed::<PlanVoiceCapture>();
    drop(jobs);

    // Committing gen-1 proposal while gen-2 is still Transcribed/Planning must be rejected (422).
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&recorder)
        .json(json!({
            "run_id": gen1_prop.run_id,
            "items": [{ "id": gen1_prop.id }]
        }))
        .await
        .assert_status(422);

    // PlanVoiceCapture must receive the edited transcript (not the cleared old segments).
    let fake_gen2 = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            note: None,
            tasks: vec![PlannedVoiceTask {
                title: "Corrected task".to_owned(),
                description: None,
                owner_name: None,
                owner_id: None,
                due_date: None,
                priority: None,
                link_to_note: false,
                source_quote: "Corrected executive name".to_owned(),
                evidence_timestamp_seconds: None,
                date_unclear: false,
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();
    PlanVoiceCapture {
        capture_id: capture.id,
        generation: 2,
    }
    .handle()
    .await?;
    fake_gen2.assert_prompted(|recorded| {
        recorded.text.contains("Corrected executive name") && !recorded.text.contains("Wrong old name")
    });
    drop(fake_gen2);

    // 2. Switching mode to Transcript supersedes pending proposals, keeps pending_count == 0, and pushes no job.
    let jobs = queue::fake();
    app.post(route!(voice_capture_plans::store, &capture)?)
        .acting_as(&recorder)
        .json(json!({ "mode": "transcript" }))
        .await
        .assert_ok();
    jobs.assert_not_pushed::<PlanVoiceCapture>();
    drop(jobs);
    assert_eq!(voice_captures::pending_count(recorder.id).await?, 0);
    assert_eq!(
        AiProposal::query()
            .filter(
                AiProposal::for_source(recorder.id, AiProposal::SOURCE_VOICE_CAPTURE, capture.id)
                    & AiProposal::pending()
            )
            .count()
            .await?,
        0
    );

    // 3. POST /retry refuses a Failed capture that already has a persisted transcript (prevents STT double-billing).
    VoiceCapture::query()
        .filter(VoiceCapture::id.eq(capture.id))
        .update()
        .status(VoiceCaptureStatus::Failed)
        .await?;
    app.post(route!(voice_capture_retries::store, &capture)?)
        .acting_as(&recorder)
        .json(json!({}))
        .await
        .assert_status(422);

    // 4. ReconcileVoiceCaptures recovers a stuck Transcribed capture whose PlanVoiceCapture dispatch was missed.
    let old_time: Timestamp = laravel::now().minus(90.seconds()).into();
    let stuck = create!(VoiceCapture::factory().transcribed("Need planning recovery") {
        owner_id: recorder.id,
        mode: VoiceCaptureMode::Auto,
        dispatched_at: None::<Timestamp>,
        updated_at: old_time,
    })
    .await?;
    let jobs = queue::fake();
    ReconcileVoiceCaptures.handle().await?;
    jobs.assert_pushed::<PlanVoiceCapture>();
    drop(jobs);

    // 5. Restore SQL cancels `transcribed` captures and bumps generation (VOICE-B07).
    let waiting_for_plan = create!(VoiceCapture::factory().transcribed("Captured before backup") {
        owner_id: recorder.id,
        mode: VoiceCaptureMode::Auto,
    })
    .await?;
    db::default_connection()?
        .query(backups::CANCEL_PENDING_AI_RUNS)
        .statement()
        .await?;
    let after_restore = VoiceCapture::find_or_fail(waiting_for_plan.id).await?;
    assert_eq!(after_restore.status, VoiceCaptureStatus::Cancelled);
    assert_eq!(after_restore.attempt_generation, 2);

    // Clean up stuck capture notification assertion sanity.
    assert!(VoiceCapture::find(stuck.id).await?.is_some());

    // 6. VOICE-B08: 1-letter Arabic STT phonetic typo resolves uniquely; shared first name surfaces 1-click candidates.
    let talal = Person::factory().named("طلال السبيعي").assignable().create().await?;
    let mohammed_a = Person::factory().named("محمد القحطاني").assignable().create().await?;
    let mohammed_b = Person::factory().named("محمد الجماز").assignable().create().await?;
    let people = vec![talal.clone(), mohammed_a.clone(), mohammed_b.clone()];

    let mut warnings = Vec::new();
    let (resolved_id, resolved_name) =
        app::actions::proposals::resolve_owner_for_proposal(None, Some("طلال السباعي"), &people, &mut warnings);
    assert_eq!(resolved_id, Some(talal.id));
    assert_eq!(resolved_name.as_deref(), Some("طلال السبيعي"));
    assert!(warnings.is_empty());

    let mut shared_first_warnings = Vec::new();
    let (ambiguous_id, _) = app::actions::proposals::resolve_owner_for_proposal(
        None,
        Some("محمد السالم"),
        &people,
        &mut shared_first_warnings,
    );
    assert_eq!(ambiguous_id, None);
    assert_eq!(shared_first_warnings[0].code, "ambiguous_owner");
    assert_eq!(shared_first_warnings[0].candidates.len(), 2);

    let mut unknown_warnings = Vec::new();
    let (unknown_id, _) =
        app::actions::proposals::resolve_owner_for_proposal(None, Some("خالد النمر"), &people, &mut unknown_warnings);
    assert_eq!(unknown_id, None);
    assert_eq!(unknown_warnings[0].code, "unknown_owner");

    // 7. VOICE-B09: deleting a zero-proposal Ready capture removes its record, audio file, and any voice.ready notification.
    let greeting_audio = format!("voice/{}/greeting.wav", recorder.id);
    disk.put(&greeting_audio, b"RIFF0000WAVEfmt ").await?;
    let greeting = create!(VoiceCapture::factory().transcribed("السلام عليكم") {
        owner_id: recorder.id,
        mode: VoiceCaptureMode::Auto,
        status: VoiceCaptureStatus::Ready,
        audio_path: greeting_audio.clone(),
        audio_mime: "audio/wav".to_owned(),
    })
    .await?;
    app.delete(route!(voice_captures_handler::destroy, &greeting)?)
        .acting_as(&recorder)
        .await
        .assert_status(204);
    assert!(VoiceCapture::find(greeting.id).await?.is_none());
    assert!(!disk.exists(&greeting_audio).await?);

    Ok(())
}

#[laravel::test]
async fn voice_b08_b09_committee_matching_and_note_commit_guards(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let recorder = User::factory().create().await?;
    configure_ai_voice_and_text(&app, &admin).await?;

    // VOICE-B08/B09: committee resolution avoids false substring/middle-word matches, persists active committee on
    // CreateNote commit, and rejects archived committees (422).
    let it_committee = Committee::factory().named("IT").create().await?;
    let board_audit = Committee::factory().named("Board Audit Committee").create().await?;
    let financial_audit = Committee::factory().named("لجنة المراجعة المالية").create().await?;
    let archived_committee = create!(Committee::factory().named("لجنة قديمة") {
        status: CommitteeStatus::Archived,
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let active_committees = vec![it_committee.clone(), board_audit.clone(), financial_audit.clone()];

    // "Audit Committee" must match "Board Audit Committee", NOT "IT" (via substring "it").
    let mut audit_warnings = Vec::new();
    let (audit_id, _) = app::actions::proposals::resolve_committee_for_proposal(
        None,
        Some("Audit Committee"),
        &active_committees,
        &mut audit_warnings,
    );
    assert_eq!(audit_id, Some(board_audit.id));
    assert!(audit_warnings.is_empty());

    // Middle-word difference ("Board Risk Committee" vs "Board Audit Committee") must NOT auto-link.
    let mut risk_warnings = Vec::new();
    let (risk_id, _) = app::actions::proposals::resolve_committee_for_proposal(
        None,
        Some("Board Risk Committee"),
        &active_committees,
        &mut risk_warnings,
    );
    assert_eq!(risk_id, None);
    assert_eq!(risk_warnings[0].code, "unknown_committee");

    // Arabic middle-word difference ("لجنة الشؤون المالية" vs "لجنة المراجعة المالية") must NOT auto-link.
    let mut ar_warnings = Vec::new();
    let (ar_id, _) = app::actions::proposals::resolve_committee_for_proposal(
        None,
        Some("لجنة الشؤون المالية"),
        &active_committees,
        &mut ar_warnings,
    );
    assert_eq!(ar_id, None);
    assert_eq!(ar_warnings[0].code, "unknown_committee");

    // Generic word alone ("لجنة") must NOT auto-link even when only one Arabic committee exists.
    let mut generic_warnings = Vec::new();
    let (generic_id, _) = app::actions::proposals::resolve_committee_for_proposal(
        None,
        Some("لجنة"),
        std::slice::from_ref(&financial_audit),
        &mut generic_warnings,
    );
    assert_eq!(generic_id, None);
    assert_eq!(generic_warnings[0].code, "unknown_committee");

    // Committing a CreateNote proposal persists active committee_id and rejects archived committee_id (422).
    let committee_capture = create!(VoiceCapture::factory().transcribed("محضر لجنة المراجعة المالية") {
        owner_id: recorder.id,
        mode: VoiceCaptureMode::Note,
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    let fake_committee_plan = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            note: Some(PlannedVoiceNote {
                title: "محضر لجنة المراجعة المالية".to_owned(),
                content: "تفاصيل الاجتماع".to_owned(),
                note_date: Some("2026-12-23".to_owned()),
                committee_name: Some("لجنة المراجعة المالية".to_owned()),
                committee_id: None,
                tags: vec!["Finance".to_owned()],
                source_quote: "محضر لجنة المراجعة المالية".to_owned(),
                evidence_timestamp_seconds: None,
            }),
            tasks: vec![],
            ..Default::default()
        })
        .prevent_stray_prompts();
    PlanVoiceCapture {
        capture_id: committee_capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_committee_plan);

    let note_prop = AiProposal::query()
        .filter(AiProposal::for_source(
            recorder.id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            committee_capture.id,
        ))
        .first()
        .await?
        .expect("committee note proposal");

    // Overriding with an archived committee must be refused (422).
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&recorder)
        .json(json!({
            "run_id": note_prop.run_id,
            "items": [{
                "id": note_prop.id,
                "payload": {
                    "title": "محضر لجنة المراجعة المالية",
                    "content": "تفاصيل الاجتماع",
                    "note_date": "2026-12-23",
                    "committee_id": archived_committee.id,
                    "tags": ["Finance"]
                }
            }]
        }))
        .await
        .assert_status(422);

    // Committing with the active committee succeeds and persists Note.committee_id.
    let committed: Value = app
        .post(route!(ai_proposal_commits::store)?)
        .acting_as(&recorder)
        .json(json!({
            "run_id": note_prop.run_id,
            "items": [{ "id": note_prop.id }]
        }))
        .await
        .assert_ok()
        .json();
    let created_note_id: laravel::str::Uuid = committed["committed"][0]["entity_id"].as_str().unwrap().parse()?;
    let created_note = Note::find_or_fail(created_note_id).await?;
    assert_eq!(created_note.committee_id, Some(financial_audit.id));

    Ok(())
}

#[laravel::test]
async fn stage6_decisions_policy_gating_kpi_readings_numerals_comments_and_contextual_dictation(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let scoped = User::factory().scoped().create().await?;
    configure_ai_voice_and_text(&app, &admin).await?;

    let committee = create!(Committee::factory().named("لجنة التحول الرقمي") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let kpi = create!(Kpi::factory().named("نسبة الإنجاز") {
        unit: Unit::Percent,
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let task = create!(Task::factory().titled("مراجعة خطة الربع الرابع") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let open_note = create!(Note::factory()
        .titled("محضر اجتماع التحول")
        .of_committee(&committee) {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;

    // 1. Contextual dictation upload validates target policy: scoped user gets 404 on admin's note, admin succeeds.
    app.post(route!(voice_uploads::store)?)
        .acting_as(&scoped)
        .json(json!({
            "mode": "auto",
            "declared_mime": "audio/wav",
            "target_type": "note",
            "target_id": open_note.id,
        }))
        .await
        .assert_not_found();

    app.post(route!(voice_uploads::store)?)
        .acting_as(&admin)
        .json(json!({
            "mode": "auto",
            "declared_mime": "audio/wav",
            "target_type": "note",
            "target_id": open_note.id,
        }))
        .await
        .assert_ok();

    // 2. PlanVoiceCapture with open Note context drafts:
    //    - Task linked to open_note & inheriting committee
    //    - Formal Committee Decision (COMM-B09) + tentative decision (tentative_proposal warning, unselected)
    //    - KPI Reading with Arabic-Indic numerals ("٩٢٫٥٪" -> 92.5)
    //    - Comment on an existing visible Task
    let capture = create!(VoiceCapture::factory().transcribed("تم اعتماد خطة التحول بنسبة ٩٢٫٥٪ مع تعليق على المهمة") {
        owner_id: admin.id,
        mode: VoiceCaptureMode::Auto,
        target_type: "note".to_owned(),
        target_id: open_note.id,
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;

    let fake_plan = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            note: None,
            tasks: vec![PlannedVoiceTask {
                title: "تحديث مؤشرات التحول".to_owned(),
                source_quote: "خطة التحول".to_owned(),
                ..Default::default()
            }],
            decisions: vec![
                PlannedVoiceDecision {
                    title: "اعتماد خارطة طريق التحول الرقمي".to_owned(),
                    rationale: Some("توافق الأعضاء".to_owned()),
                    decision_date: Some("2026-12-23".to_owned()),
                    committee_name: Some("لجنة التحول الرقمي".to_owned()),
                    tentative: false,
                    source_quote: "تم اعتماد خطة التحول".to_owned(),
                    ..Default::default()
                },
                PlannedVoiceDecision {
                    title: "النظر في توسعة الميزانية".to_owned(),
                    committee_name: Some("لجنة التحول الرقمي".to_owned()),
                    tentative: true,
                    source_quote: "النظر في توسعة الميزانية".to_owned(),
                    ..Default::default()
                },
            ],
            kpi_readings: vec![PlannedVoiceKpiReading {
                kpi_name: Some("نسبة الإنجاز".to_owned()),
                value: "٩٢٫٥٪".to_owned(),
                reading_date: Some("2026-12-23".to_owned()),
                note: Some("تحديث نهاية الربع".to_owned()),
                source_quote: "بنسبة ٩٢٫٥٪".to_owned(),
                ..Default::default()
            }],
            comments: vec![PlannedVoiceComment {
                entity_type: "task".to_owned(),
                entity_id: Some(task.id.to_string()),
                entity_label: Some(task.title.clone()),
                body: "جاهز للعرض الأسبوع القادم".to_owned(),
                source_quote: "مع تعليق على المهمة".to_owned(),
                ..Default::default()
            }],
        })
        .prevent_stray_prompts();

    PlanVoiceCapture {
        capture_id: capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_plan);

    let view: Value = app
        .get(route!(voice_captures_handler::show, &capture)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(view["target_type"], json!("note"));
    assert_eq!(view["target_label"], json!("محضر اجتماع التحول"));

    let cards = view["proposals"].as_array().unwrap();
    assert_eq!(cards.len(), 5);

    // Task inherited contextual open_note & committee.
    assert_eq!(cards[0]["kind"], json!("create_task"));
    assert_eq!(cards[0]["payload"]["source_note_id"], json!(open_note.id.to_string()));
    assert_eq!(cards[0]["payload"]["committee_id"], json!(committee.id.to_string()));

    // Formal decision is selected by default; tentative decision has warning and default_selected = false.
    assert_eq!(cards[1]["kind"], json!("create_committee_decision"));
    assert_eq!(cards[1]["default_selected"], json!(true));
    assert_eq!(cards[2]["kind"], json!("create_committee_decision"));
    assert_eq!(cards[2]["default_selected"], json!(false));
    assert_eq!(cards[2]["warnings"][0]["code"], json!("tentative_proposal"));

    // KPI reading normalized Arabic-Indic digits ("٩٢٫٥٪" -> "92.5").
    assert_eq!(cards[3]["kind"], json!("create_kpi_reading"));
    assert_eq!(cards[3]["payload"]["kpi_id"], json!(kpi.id.to_string()));
    assert_eq!(cards[3]["payload"]["value"], json!("92.5"));
    assert_eq!(cards[3]["default_selected"], json!(true));

    // Comment resolved to visible task.
    assert_eq!(cards[4]["kind"], json!("create_comment"));
    assert_eq!(cards[4]["payload"]["entity_id"], json!(task.id.to_string()));
    assert_eq!(cards[4]["default_selected"], json!(true));

    // Commit formal decision + KPI reading + comment in one batch.
    let run_id = cards[0]["run_id"].as_str().unwrap();
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": run_id,
            "items": [
                { "id": cards[1]["id"] },
                { "id": cards[3]["id"] },
                { "id": cards[4]["id"] },
            ]
        }))
        .await
        .assert_ok();

    assert_eq!(
        CommitteeDecision::query()
            .filter(CommitteeDecision::committee_id.eq(committee.id) & CommitteeDecision::live())
            .count()
            .await?,
        1
    );
    let reading = KpiReading::query()
        .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::live())
        .first()
        .await?
        .expect("KPI reading created");
    assert_eq!(reading.value.to_string(), "92.5000");
    assert_eq!(
        Comment::query()
            .filter(Comment::entity_type.eq("task") & Comment::entity_id.eq(task.id))
            .count()
            .await?,
        1
    );

    // 3. KPIS-I01 duplicate-date check: a second voice reading on 2026-12-23 gets `duplicate_kpi_reading`,
    //    refuses commit without overwrite (422), and updates cleanly when `overwrite: true`.
    let dup_capture = create!(VoiceCapture::factory().transcribed("تحديث نسبة الإنجاز إلى 95%") {
        owner_id: admin.id,
        mode: VoiceCaptureMode::Auto,
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    let fake_dup = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            kpi_readings: vec![PlannedVoiceKpiReading {
                kpi_name: Some("نسبة الإنجاز".to_owned()),
                value: "95".to_owned(),
                reading_date: Some("2026-12-23".to_owned()),
                source_quote: "إلى 95%".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();
    PlanVoiceCapture {
        capture_id: dup_capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_dup);

    let dup_prop = AiProposal::query()
        .filter(AiProposal::for_source(
            admin.id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            dup_capture.id,
        ))
        .first()
        .await?
        .expect("duplicate kpi proposal");
    assert!(dup_prop.warnings.0.iter().any(|w| w.code == "duplicate_kpi_reading"));

    // Without overwrite: refused (422).
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": dup_prop.run_id,
            "items": [{ "id": dup_prop.id }]
        }))
        .await
        .assert_status(422);

    // With explicit overwrite: true -> succeeds and replaces value on 2026-12-23.
    let mut overwrite_payload = dup_prop.payload.0.clone();
    overwrite_payload["overwrite"] = json!(true);
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": dup_prop.run_id,
            "items": [{ "id": dup_prop.id, "payload": overwrite_payload }]
        }))
        .await
        .assert_ok();

    let updated_reading = KpiReading::find_or_fail(reading.id).await?;
    assert_eq!(updated_reading.value.to_string(), "95.0000");

    // 4. Policy gating (COMM-B09): scoped member without CommitteePolicy::update gets zero decision proposals.
    let scoped_capture = create!(VoiceCapture::factory().transcribed("قررت لجنة التحول الرقمي اعتماد المشروع") {
        owner_id: scoped.id,
        mode: VoiceCaptureMode::Auto,
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    let fake_scoped = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            decisions: vec![PlannedVoiceDecision {
                title: "قرار غير مصرح".to_owned(),
                committee_id: Some(committee.id.to_string()),
                committee_name: Some(committee.name.clone()),
                source_quote: "اعتماد المشروع".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();
    PlanVoiceCapture {
        capture_id: scoped_capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_scoped);

    let scoped_props = AiProposal::query()
        .filter(AiProposal::for_source(
            scoped.id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            scoped_capture.id,
        ))
        .get()
        .await?;
    assert!(scoped_props.is_empty());

    Ok(())
}

#[laravel::test]
async fn stage6_boundary_and_negative_paths(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let scoped = User::factory().scoped().create().await?;
    configure_ai_voice_and_text(&app, &admin).await?;

    let committee = create!(Committee::factory().named("Board Committee") {
        created_by: Some(admin.id),
    })
    .await?;
    let archived_committee = create!(Committee::factory().named("Archived Committee").archived() {
        created_by: Some(admin.id),
    })
    .await?;
    let unlinked_note = create!(Note::factory().titled("Personal Scratchpad") {
        created_by: Some(admin.id),
        committee_id: None,
    })
    .await?;
    let trashed_note = create!(Note::factory().titled("Deleted Note").trashed() {
        created_by: Some(admin.id),
    })
    .await?;
    let kpi = create!(Kpi::factory().named("Quarterly Budget") {
        unit: Unit::Sar,
        created_by: Some(admin.id),
    })
    .await?;
    let external_contact = create!(Person::factory().named("External Advisor") {
        is_assignable: false,
    })
    .await?;

    // 1. validate_target rejects archived committee (404), trashed note (404), and hidden/read-only note (404).
    app.post(route!(voice_uploads::store)?)
        .acting_as(&admin)
        .json(json!({
            "mode": "meeting",
            "declared_mime": "audio/webm",
            "target_type": "committee",
            "target_id": archived_committee.id,
        }))
        .await
        .assert_status(404);

    app.post(route!(voice_uploads::store)?)
        .acting_as(&admin)
        .json(json!({
            "mode": "auto",
            "declared_mime": "audio/webm",
            "target_type": "note",
            "target_id": trashed_note.id,
        }))
        .await
        .assert_status(404);

    app.post(route!(voice_uploads::store)?)
        .acting_as(&scoped)
        .json(json!({
            "mode": "auto",
            "declared_mime": "audio/webm",
            "target_type": "note",
            "target_id": unlinked_note.id,
        }))
        .await
        .assert_status(404);

    // 2. Unlinking a committee decision from an unselected/dismissed parent note succeeds (`unlink_orphaned_children: true`),
    //    AND an unlinked task (`link_to_note: false`) does NOT inherit the drafted note's committee.
    let unlink_capture = create!(VoiceCapture::factory().transcribed("Board meeting plus personal reminder") {
        owner_id: admin.id,
        mode: VoiceCaptureMode::Auto,
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    let fake_unlink = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            note: Some(PlannedVoiceNote {
                title: "Board Notes".to_owned(),
                content: "Discussed Q4.".to_owned(),
                committee_id: Some(committee.id.to_string()),
                committee_name: Some(committee.name.clone()),
                source_quote: "Board meeting".to_owned(),
                ..Default::default()
            }),
            tasks: vec![PlannedVoiceTask {
                title: "Renew passport".to_owned(),
                link_to_note: false,
                source_quote: "personal reminder".to_owned(),
                ..Default::default()
            }],
            decisions: vec![PlannedVoiceDecision {
                title: "Approve Q4 expansion".to_owned(),
                committee_id: Some(committee.id.to_string()),
                committee_name: Some(committee.name.clone()),
                link_to_note: true,
                source_quote: "Approve Q4".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();
    PlanVoiceCapture {
        capture_id: unlink_capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_unlink);

    let unlink_props = AiProposal::query()
        .filter(AiProposal::for_source(
            admin.id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            unlink_capture.id,
        ))
        .order_by(AiProposal::position)
        .get()
        .await?;
    assert_eq!(unlink_props.len(), 3);
    // Unlinked task must NOT inherit the drafted note's committee.
    assert!(unlink_props[1].payload.0["committee_id"].is_null());
    // Decision depends on the drafted note.
    assert_eq!(unlink_props[2].depends_on_id, Some(unlink_props[0].id));

    // Committing only the decision without unlink_orphaned_children fails (422 parent_unselected).
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": unlink_props[2].run_id,
            "items": [{ "id": unlink_props[2].id }]
        }))
        .await
        .assert_status(422);

    // Committing only the decision WITH unlink_orphaned_children: true succeeds and clears source_note_id.
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": unlink_props[2].run_id,
            "items": [{ "id": unlink_props[2].id }],
            "unlink_orphaned_children": true
        }))
        .await
        .assert_ok();
    let unlinked_decision = CommitteeDecision::query()
        .filter(CommitteeDecision::committee_id.eq(committee.id) & CommitteeDecision::live())
        .first()
        .await?
        .expect("unlinked decision created");
    assert_eq!(unlinked_decision.source_note_id, None);

    // 3. Dictating a committee decision inside an unlinked note leaves source_note_id = None so commit succeeds,
    //    external non-assignable contacts resolve for comments, and out-of-range KPI readings are rejected (422).
    let mixed_capture = create!(VoiceCapture::factory().transcribed("Board decision, external comment, huge KPI") {
        owner_id: admin.id,
        mode: VoiceCaptureMode::Auto,
        target_type: Some("note".to_owned()),
        target_id: Some(unlinked_note.id),
        approved_destination_label: "api.openai.com".to_owned(),
        approved_destination_local: false,
    })
    .await?;
    let fake_mixed = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            decisions: vec![PlannedVoiceDecision {
                title: "Authorize hiring plan".to_owned(),
                committee_id: Some(committee.id.to_string()),
                committee_name: Some(committee.name.clone()),
                source_quote: "Board decision".to_owned(),
                ..Default::default()
            }],
            kpi_readings: vec![PlannedVoiceKpiReading {
                kpi_id: Some(kpi.id.to_string()),
                value: "99999999999".to_owned(),
                reading_date: Some("2026-12-23".to_owned()),
                source_quote: "huge KPI".to_owned(),
                ..Default::default()
            }],
            comments: vec![PlannedVoiceComment {
                entity_type: "person".to_owned(),
                entity_label: Some("External Advisor".to_owned()),
                body: "Follow up on legal review.".to_owned(),
                source_quote: "external comment".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();
    PlanVoiceCapture {
        capture_id: mixed_capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_mixed);

    let mixed_props = AiProposal::query()
        .filter(AiProposal::for_source(
            admin.id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            mixed_capture.id,
        ))
        .order_by(AiProposal::position)
        .get()
        .await?;
    assert_eq!(mixed_props.len(), 3);
    assert!(mixed_props[0].payload.0["source_note_id"].is_null());
    assert_eq!(
        mixed_props[2].payload.0["entity_id"],
        json!(external_contact.id.to_string())
    );

    // Decision + external-person comment commit cleanly.
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": mixed_props[0].run_id,
            "items": [{ "id": mixed_props[0].id }, { "id": mixed_props[2].id }]
        }))
        .await
        .assert_ok();
    assert_eq!(
        Comment::query()
            .filter(Comment::entity_type.eq("person") & Comment::entity_id.eq(external_contact.id))
            .count()
            .await?,
        1
    );

    // Out-of-range KPI reading (> 9_999_999_999) is rejected with 422.
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": mixed_props[1].run_id,
            "items": [{ "id": mixed_props[1].id }]
        }))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn ai_b17_voice_planning_flags_semantic_duplicate_tasks_and_decisions_with_existing_matches(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_voice_and_text(&app, &admin).await?;
    let profile = enable_semantic_search(&admin).await?;

    let member = create!(User::factory() {
        access_scope: AccessScope::Own,
    })
    .await?;
    let now = Timestamp::from(laravel::now());
    let hash = "f".repeat(64);
    let match_vec = Vector::from(basis_vec(0));

    let visible_task = create!(Task::factory().titled("إرسال ملف اجتماع مجلس الإدارة") {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    let hidden_task = create!(Task::factory().titled("Confidential board pack") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let committee = create!(Committee::factory().named("Finance Committee") {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    let existing_decision = create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: "FIN-2026-02",
        title: "اعتماد سياسة المشتريات السنوية",
        decision_date: date(2026, 12, 20),
        search_text: "fin-2026-02\nاعتماد سياسة المشتريات السنوية",
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;

    db::table("task_embeddings")
        .insert([
            values! {
                task_id: visible_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: visible_task.revision,
                embedded_at: now,
            },
            values! {
                task_id: hidden_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: hidden_task.revision,
                embedded_at: now,
            },
        ])
        .await?;
    db::table("committee_decision_embeddings")
        .insert(values! {
            committee_decision_id: existing_decision.id,
            embedding: match_vec.clone(),
            embedding_profile: profile.as_str(),
            content_hash: hash.as_str(),
            source_revision: existing_decision.revision,
            embedded_at: now,
        })
        .await?;

    let capture = create!(VoiceCapture {
        owner_id: member.id,
        mode: VoiceCaptureMode::Auto,
        status: VoiceCaptureStatus::Transcribed,
        attempt_generation: 1,
        audio_mime: "audio/webm",
        audio_bytes: 1024_i64,
        audio_sha256: hash.as_str(),
        duration_seconds: 12,
        captured_at: now,
        transcript: "Send the board pack and approve the annual procurement policy.",
        approved_destination_label: "api.openai.com",
        approved_destination_local: false,
    })
    .await?;

    // Scoped member voice capture flags semantic duplicate task strictly against visible task (never admin's hidden task).
    let fake_voice = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            tasks: vec![PlannedVoiceTask {
                title: "Send the board pack".to_owned(),
                source_quote: "Send the board pack".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();
    let embeddings = ai::fake_embeddings().reply([basis_vec(0)]).prevent_stray_embeddings();

    PlanVoiceCapture {
        capture_id: capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_voice);
    drop(embeddings);

    let props = AiProposal::query()
        .filter(AiProposal::for_source(
            member.id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            capture.id,
        ))
        .order_by(AiProposal::position)
        .get()
        .await?;
    assert_eq!(props.len(), 1);

    let task_card = ProposalCard::from(props[0].clone());
    assert!(!task_card.default_selected);
    assert_eq!(task_card.warnings[0].code, "possible_duplicate");
    assert_eq!(task_card.warnings[0].matches.len(), 1);
    assert_eq!(task_card.warnings[0].matches[0].entity_type, "task");
    assert_eq!(task_card.warnings[0].matches[0].id, visible_task.id);
    // Only the id is stored; the reviewer's list reads the title from the live record.
    assert!(task_card.warnings[0].matches[0].title.is_empty());
    let shown = app::actions::proposals::list_for_voice_captures(&member, &[capture.id]).await?;
    assert_eq!(
        shown[&capture.id][0].warnings[0].matches[0].title,
        "إرسال ملف اجتماع مجلس الإدارة"
    );

    // Full-access user voice capture also flags semantically matching committee decisions.
    let admin_capture = create!(VoiceCapture {
        owner_id: admin.id,
        mode: VoiceCaptureMode::Auto,
        status: VoiceCaptureStatus::Transcribed,
        attempt_generation: 1,
        audio_mime: "audio/webm",
        audio_bytes: 1024_i64,
        audio_sha256: hash.as_str(),
        duration_seconds: 10,
        captured_at: now,
        transcript: "Finance Committee approved the annual procurement policy.",
        approved_destination_label: "api.openai.com",
        approved_destination_local: false,
    })
    .await?;
    let fake_admin_voice = VoicePlannerAgent::fake()
        .reply(VoicePlanOutput {
            decisions: vec![PlannedVoiceDecision {
                title: "Approve annual procurement policy".to_owned(),
                committee_id: Some(committee.id.to_string()),
                committee_name: Some(committee.name.clone()),
                source_quote: "approved the annual procurement policy".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        })
        .prevent_stray_prompts();
    let decision_embeddings = ai::fake_embeddings().reply([basis_vec(0)]).prevent_stray_embeddings();
    PlanVoiceCapture {
        capture_id: admin_capture.id,
        generation: 1,
    }
    .handle()
    .await?;
    drop(fake_admin_voice);
    drop(decision_embeddings);

    let admin_props = AiProposal::query()
        .filter(AiProposal::for_source(
            admin.id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            admin_capture.id,
        ))
        .order_by(AiProposal::position)
        .get()
        .await?;
    assert_eq!(admin_props.len(), 1);

    let decision_card = ProposalCard::from(admin_props[0].clone());
    assert!(!decision_card.default_selected);
    assert_eq!(decision_card.warnings[0].code, "possible_duplicate");
    assert_eq!(decision_card.warnings[0].matches.len(), 1);
    assert_eq!(decision_card.warnings[0].matches[0].entity_type, "committee_decision");
    assert_eq!(decision_card.warnings[0].matches[0].id, existing_decision.id);
    assert_eq!(decision_card.warnings[0].matches[0].committee_id, Some(committee.id));

    Ok(())
}
