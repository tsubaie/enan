use std::collections::{HashMap, HashSet};

use laravel::ai::Agent;
use laravel::auth::Authorizable;
use laravel::context;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::queue::{Queueable, job};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::json;

use crate::actions::proposals::{
    self, CommentProposalPayload, CommentTargetOption, CreateNoteProposalPayload, DecisionProposalPayload,
    DraftProposal, KpiReadingProposalPayload, TaskProposalPayload,
};
use crate::actions::{ai_settings, notes, search, settings as settings_actions};
use crate::ai::agents::{
    PlannedVoiceComment, PlannedVoiceDecision, PlannedVoiceKpiReading, PlannedVoiceNote, PlannedVoiceTask,
    VoicePlanOutput, VoicePlannerAgent,
};
use crate::ai::budget::{self, ReservationRequest, Settlement};
use crate::ai::capabilities;
use crate::ai::providers;
use crate::events::VoiceCaptureReady;
use crate::models::{
    AiModality, AiProposal, Committee, CommitteeDecision, CommitteePolicy, CommitteeStatus, Kpi, KpiReading, Note,
    NotePolicy, Person, ProposalKind, ProposalStatus, ProposalWarning, ProposalWarningMatch, Task, TaskPriority, Unit,
    User, VoiceCapture, VoiceCaptureMode, VoiceCaptureStatus,
};
use crate::support::search::normalize;
use crate::support::settings::TIMEZONE;

const MAX_OUTPUT_TOKENS: u32 = 4096;
const PROMPT_OVERHEAD_TOKENS: u64 = 1500;
const MAX_TITLE_CHARS: usize = 500;
const MAX_BODY_CHARS: usize = 50_000;
const MAX_COMMENT_CHARS: usize = 1000;
const MAX_READING_NOTE_CHARS: usize = 2000;
const NOTE_TAG_LIMIT: usize = 5;
const MAX_TAG_CHARS: usize = 50;

/// VOICE-B08, VOICE-B09:
/// Grounded voice-to-proposals planning job chained after transcript persistence.
/// Retrying planning or re-drafting an edited transcript NEVER re-transcribes audio.
#[derive(Queueable)]
pub struct PlanVoiceCapture {
    pub capture_id: Uuid,
    pub generation: i32,
}

#[job(queue = "voice", tries = 2, timeout = 120.seconds())]
impl PlanVoiceCapture {
    pub async fn handle(self) -> laravel::Result<()> {
        let tz = settings_actions::text("workspace.timezone")
            .await
            .unwrap_or_else(|_| "UTC".to_owned());
        context::add_hidden(TIMEZONE, tz.clone());

        let Some(capture) = VoiceCapture::find(self.capture_id).await? else {
            return Ok(());
        };

        // Fence stale or already-claimed planning attempts (VOICE-B03, VOICE-B09).
        if capture.attempt_generation != self.generation || capture.status != VoiceCaptureStatus::Transcribed {
            return Ok(());
        }

        let now: Timestamp = laravel::now().into();
        if capture.is_transcript_expired(now) {
            return Ok(());
        }

        // Transcript-only mode finishes directly without a text LLM call.
        if capture.mode == VoiceCaptureMode::Transcript {
            let transitioned = VoiceCapture::query()
                .filter(
                    VoiceCapture::id.eq(capture.id)
                        & VoiceCapture::attempt_generation.eq(self.generation)
                        & VoiceCapture::status.eq(VoiceCaptureStatus::Transcribed),
                )
                .update()
                .status(VoiceCaptureStatus::Ready)
                .error_code(None::<String>)
                .await?;
            if transitioned > 0 {
                VoiceCaptureReady {
                    capture_id: capture.id,
                    owner_id: capture.owner_id,
                }
                .dispatch()
                .await?;
            }
            return Ok(());
        }

        let Some(transcript) = capture
            .transcript
            .as_deref()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
        else {
            fail_fenced(capture.id, self.generation, "empty_transcript").await?;
            return Ok(());
        };

        // Live policy & member checks before calling any text provider (AI-B03, AI-B14).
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

        let attempts = match providers::plan_attempts(AiModality::Text, Some(&owner), None).await? {
            Ok(attempts) => attempts,
            Err(refusal) => {
                fail_fenced(capture.id, self.generation, refusal.code()).await?;
                return Ok(());
            }
        };

        let primary = &attempts[0];
        if capture.approved_destination_local && !primary.endpoint.is_local {
            fail_fenced(capture.id, self.generation, "destination_changed").await?;
            return Ok(());
        }

        // Claim execution strictly once (`Transcribed -> Planning`).
        let claimed = VoiceCapture::query()
            .filter(
                VoiceCapture::id.eq(capture.id)
                    & VoiceCapture::attempt_generation.eq(self.generation)
                    & VoiceCapture::status.eq(VoiceCaptureStatus::Transcribed),
            )
            .update()
            .status(VoiceCaptureStatus::Planning)
            .await?;
        if claimed == 0 {
            return Ok(());
        }

        let viewer = owner.viewer_scope().await?;
        let assignable_people = Person::query()
            .filter(Person::live() & Person::is_assignable.eq(true))
            .order_by(Person::full_name)
            .order_by(Person::id)
            .get()
            .await?;
        let speaker = assignable_people
            .iter()
            .find(|person| person.user_id == Some(owner.id))
            .map(|person| (Some(person.id), person.full_name.clone()))
            .or_else(|| {
                let trimmed = owner.name.trim();
                (!trimmed.is_empty()).then(|| (None, trimmed.to_owned()))
            });
        let workspace_tags: Vec<String> = notes::tags(viewer).await?.into_iter().map(|entry| entry.tag).collect();
        let active_committees = Committee::query()
            .filter(Committee::active())
            .filter(Committee::visible_to(viewer))
            .order_by(Committee::sort_order)
            .order_by(Committee::id)
            .get()
            .await?;

        let editable_committees = if owner.can(CommitteePolicy::update_any, ()).await? {
            active_committees.clone()
        } else {
            Vec::new()
        };

        let visible_kpis = Kpi::query()
            .filter(Kpi::live())
            .filter(Kpi::visible_to(viewer))
            .order_by(Kpi::sort_order)
            .order_by(Kpi::id)
            .get()
            .await?;

        let recent_tasks = Task::query()
            .filter(Task::live() & Task::open())
            .filter(Task::directly_visible_to(viewer))
            .order_by(Task::updated_at.desc())
            .order_by(Task::id.desc())
            .limit(40)
            .get()
            .await?;
        let commentable_people = Person::query()
            .filter(Person::live())
            .order_by(Person::full_name)
            .order_by(Person::id)
            .limit(60)
            .get()
            .await?;

        let mut comment_targets = Vec::new();
        for task in &recent_tasks {
            comment_targets.push(CommentTargetOption {
                entity_type: "task".to_owned(),
                id: task.id,
                label: task.title.clone(),
            });
        }
        for person in &commentable_people {
            comment_targets.push(CommentTargetOption {
                entity_type: "person".to_owned(),
                id: person.id,
                label: person.full_name.clone(),
            });
        }
        for kpi in &visible_kpis {
            comment_targets.push(CommentTargetOption {
                entity_type: "kpi".to_owned(),
                id: kpi.id,
                label: kpi.name.clone(),
            });
        }

        let context = load_open_context(&owner, viewer, &capture, &active_committees).await?;

        // Anchor relative dates to the recording's own timestamp in workspace timezone (VOICE-B08).
        let capture_zoned = capture
            .captured_at
            .in_tz(&tz)
            .or_else(|_| capture.captured_at.in_tz("UTC"))?;
        let capture_local_date = capture_zoned.date();
        let capture_local_time = format!(
            "{:02}:{:02}",
            capture_zoned.time().hour(),
            capture_zoned.time().minute()
        );

        let prompt_body = build_transcript_prompt(&capture, &transcript);
        let estimated_input_tokens = (prompt_body.chars().count() as u64 / 3).saturating_add(PROMPT_OVERHEAD_TOKENS);
        let max_cost_micros = attempts.iter().try_fold(0_u64, |sum, attempt| {
            capabilities::text_cost_micros(attempt.pricing, estimated_input_tokens, u64::from(MAX_OUTPUT_TOKENS))
                .map(|cost| sum.saturating_add(cost))
        });

        let proposal_generation = proposals::next_voice_generation(owner.id, capture.id).await?;
        let reservation = match budget::reserve(ReservationRequest {
            actor_id: Some(owner.id),
            capability: "voice_plan".to_owned(),
            source_type: Some(AiProposal::SOURCE_VOICE_CAPTURE.to_owned()),
            source_id: Some(capture.id),
            source_revision: None,
            generation: proposal_generation,
            provider: primary.provider.as_str().to_owned(),
            model: primary.model.clone(),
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

        let semantic_search_enabled = search::semantic_search_available_for(&owner).await.unwrap_or(false);
        let mut plan_output: Option<VoicePlanOutput> = None;
        let total_attempts = attempts.len();

        for (index, attempt) in attempts.into_iter().enumerate() {
            let attempt_num = i32::try_from(index + 1).unwrap_or(i32::MAX);
            let is_last = index + 1 == total_attempts;

            if index > 0 {
                if !ai_settings::enabled().await? || !providers::allows(&owner).await? {
                    budget::settle(reservation.run_id, Settlement::Cancelled { attempts: attempt_num }).await?;
                    cancel_fenced(capture.id, self.generation, "ai_disabled").await?;
                    return Ok(());
                }
                if capture.approved_destination_local && !attempt.endpoint.is_local {
                    budget::settle(reservation.run_id, Settlement::Cancelled { attempts: attempt_num }).await?;
                    fail_fenced(capture.id, self.generation, "destination_changed").await?;
                    return Ok(());
                }
            }

            let agent = VoicePlannerAgent {
                user_id: owner.id,
                semantic_search_enabled,
                mode: capture.mode,
                viewer,
                speaker: speaker.clone(),
                open_context: context.prompt_description.clone(),
                capture_local_date,
                capture_local_time: capture_local_time.clone(),
                workspace_timezone: tz.clone(),
                captured_at_uncertain: capture.captured_at_uncertain,
                workspace_tags: workspace_tags.clone(),
                assignable_people: assignable_people
                    .iter()
                    .map(|person| (person.id, person.full_name.clone()))
                    .collect(),
                active_committees: active_committees
                    .iter()
                    .map(|committee| (committee.id, committee.name.clone()))
                    .collect(),
                editable_committees: editable_committees
                    .iter()
                    .map(|committee| (committee.id, committee.name.clone()))
                    .collect(),
                visible_kpis: visible_kpis
                    .iter()
                    .map(|kpi| (kpi.id, kpi.name.clone(), unit_label(kpi.unit).to_owned()))
                    .collect(),
                comment_targets: comment_targets
                    .iter()
                    .map(|target| (target.entity_type.clone(), target.id, target.label.clone()))
                    .collect(),
            };

            match agent
                .prompt(&prompt_body)
                .provider(attempt.target.clone())
                .model(attempt.model.as_str())
                .max_tokens(MAX_OUTPUT_TOKENS)
                .timeout(90.seconds())
                .await
            {
                Ok(response) => {
                    let actual_micros = capabilities::text_cost_micros(
                        attempt.pricing,
                        response.usage.input_tokens,
                        response.usage.output_tokens,
                    )
                    .unwrap_or(0);
                    budget::settle(
                        reservation.run_id,
                        Settlement::Completed {
                            actual_micros,
                            input_tokens: response.usage.input_tokens,
                            output_tokens: response.usage.output_tokens,
                            audio_seconds: 0,
                            attempts: attempt_num,
                        },
                    )
                    .await?;
                    plan_output = Some(response.output);
                    break;
                }
                Err(error) => {
                    let reason = providers::classify_provider_error(&error);
                    if !is_last {
                        tracing::warn!(
                            capture_id = %capture.id,
                            provider = attempt.provider.as_str(),
                            reason,
                            "Primary voice planner failed; trying fallback"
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
                    fail_fenced(capture.id, self.generation, reason).await?;
                    return Ok(());
                }
            }
        }

        // Fence late planning completion before persisting proposals (VOICE-B03, VOICE-B09).
        let still_current = VoiceCapture::query()
            .filter(
                VoiceCapture::id.eq(capture.id)
                    & VoiceCapture::attempt_generation.eq(self.generation)
                    & VoiceCapture::status.eq(VoiceCaptureStatus::Planning),
            )
            .exists()
            .await?;
        if !still_current {
            return Ok(());
        }

        let output = plan_output.unwrap_or_default();
        let existing_decision_matches = if output.decisions.is_empty() {
            HashMap::new()
        } else {
            load_existing_decision_matches(&editable_committees).await?
        };
        let existing_kpi_reading_dates = if output.kpi_readings.is_empty() {
            HashSet::new()
        } else {
            load_existing_kpi_reading_dates(&visible_kpis, &output.kpi_readings, capture_local_date).await?
        };

        let mut existing_task_matches: HashMap<String, ProposalWarningMatch> = HashMap::new();
        for task in &recent_tasks {
            let norm = normalize(&task.title);
            if !norm.is_empty() {
                existing_task_matches
                    .entry(norm)
                    .or_insert_with(|| ProposalWarningMatch {
                        entity_type: "task".to_owned(),
                        id: task.id,
                        title: task.title.clone(),
                        committee_id: None,
                    });
            }
        }

        let mut drafts = ground_voice_plan(
            &capture,
            capture_local_date,
            output,
            &context,
            &assignable_people,
            &existing_task_matches,
            &active_committees,
            &editable_committees,
            &existing_decision_matches,
            &visible_kpis,
            &existing_kpi_reading_dates,
            &comment_targets,
            &workspace_tags,
        );
        if semantic_search_enabled {
            proposals::attach_semantic_duplicate_warnings(&owner, viewer, &mut drafts).await?;
        }

        let drafts_empty = drafts.is_empty();
        let _ = proposals::persist_generation(
            owner.id,
            reservation.run_id,
            AiProposal::SOURCE_VOICE_CAPTURE,
            capture.id,
            None,
            proposal_generation,
            drafts,
        )
        .await?;

        let has_approved = AiProposal::query()
            .filter(
                AiProposal::for_source(owner.id, AiProposal::SOURCE_VOICE_CAPTURE, capture.id)
                    & AiProposal::status.eq(ProposalStatus::Approved),
            )
            .exists()
            .await?;

        let (final_status, completed_at) = if drafts_empty && has_approved {
            (VoiceCaptureStatus::Completed, Some(Timestamp::from(laravel::now())))
        } else if has_approved {
            (VoiceCaptureStatus::PartiallyReviewed, None)
        } else {
            (VoiceCaptureStatus::Ready, None)
        };

        let transitioned = VoiceCapture::query()
            .filter(
                VoiceCapture::id.eq(capture.id)
                    & VoiceCapture::attempt_generation.eq(self.generation)
                    & VoiceCapture::status.eq(VoiceCaptureStatus::Planning),
            )
            .update()
            .status(final_status)
            .review_completed_at(completed_at)
            .error_code(None::<String>)
            .await?;

        if transitioned > 0 {
            VoiceCaptureReady {
                capture_id: capture.id,
                owner_id: owner.id,
            }
            .dispatch()
            .await?;
        }

        Ok(())
    }
}

fn build_transcript_prompt(capture: &VoiceCapture, transcript: &str) -> String {
    if let Some(segments) = capture.transcript_segments.as_ref()
        && !segments.0.is_empty()
    {
        let lines: Vec<String> = segments
            .0
            .iter()
            .map(|seg| {
                let secs = seg.start_seconds.max(0.0) as u64;
                let stamp = format!("{:02}:{:02}", secs / 60, secs % 60);
                match seg.speaker.as_deref() {
                    Some(speaker) => format!("[{stamp}] {speaker}: {}", seg.text),
                    None => format!("[{stamp}] {}", seg.text),
                }
            })
            .collect();
        return lines.join("\n");
    }

    transcript.to_owned()
}

#[derive(Default)]
struct OpenContext {
    note_id: Option<Uuid>,
    committee: Option<(Uuid, String)>,
    prompt_description: Option<String>,
}

async fn load_open_context(
    owner: &User,
    viewer: Option<crate::models::ViewerScope>,
    capture: &VoiceCapture,
    active_committees: &[Committee],
) -> laravel::Result<OpenContext> {
    match (capture.target_type.as_deref(), capture.target_id) {
        (Some("note"), Some(note_id)) => {
            let Some(note) = Note::query()
                .filter(Note::id.eq(note_id) & Note::live())
                .filter(Note::visible_to(viewer))
                .first()
                .await?
            else {
                return Ok(OpenContext::default());
            };
            if !owner.can(NotePolicy::update, &note).await? {
                return Ok(OpenContext::default());
            }
            let committee = note.committee_id.and_then(|cid| {
                active_committees
                    .iter()
                    .find(|c| c.id == cid && c.status == CommitteeStatus::Active)
                    .map(|c| (c.id, c.name.clone()))
            });
            let committee_desc = committee
                .as_ref()
                .map(|(_, name)| format!(" (linked to committee \"{name}\")"))
                .unwrap_or_default();
            Ok(OpenContext {
                note_id: Some(note.id),
                committee,
                prompt_description: Some(format!(
                    "Open Note \"{}\"{committee_desc}. Extracted tasks and decisions will link directly to this note; only draft a new `note` if the speaker explicitly asks to create a separate note.",
                    note.title
                )),
            })
        }
        (Some("committee"), Some(committee_id)) => {
            let Some(committee) = active_committees.iter().find(|c| c.id == committee_id) else {
                return Ok(OpenContext::default());
            };
            Ok(OpenContext {
                note_id: None,
                committee: Some((committee.id, committee.name.clone())),
                prompt_description: Some(format!(
                    "Open Committee \"{}\" ({}). Drafted notes, tasks, and formal decisions belong to this committee unless another committee is explicitly named.",
                    committee.name, committee.id
                )),
            })
        }
        _ => Ok(OpenContext::default()),
    }
}

async fn load_existing_decision_matches(
    editable_committees: &[Committee],
) -> laravel::Result<HashMap<Uuid, HashMap<String, ProposalWarningMatch>>> {
    let mut map: HashMap<Uuid, HashMap<String, ProposalWarningMatch>> = HashMap::new();
    if editable_committees.is_empty() {
        return Ok(map);
    }
    let ids: Vec<Uuid> = editable_committees.iter().map(|c| c.id).collect();
    let decisions = CommitteeDecision::query()
        .filter(CommitteeDecision::committee_id.is_in(&ids) & CommitteeDecision::live())
        .get()
        .await?;
    for decision in decisions {
        let norm = normalize(&decision.title);
        if !norm.is_empty() {
            map.entry(decision.committee_id)
                .or_default()
                .entry(norm)
                .or_insert_with(|| ProposalWarningMatch {
                    entity_type: "committee_decision".to_owned(),
                    id: decision.id,
                    title: format!("{} · {}", decision.reference_code, decision.title),
                    committee_id: Some(decision.committee_id),
                });
        }
    }
    Ok(map)
}

async fn load_existing_kpi_reading_dates(
    visible_kpis: &[Kpi],
    drafted: &[PlannedVoiceKpiReading],
    capture_local_date: Date,
) -> laravel::Result<HashSet<(Uuid, Date)>> {
    let mut dates = HashSet::new();
    if visible_kpis.is_empty() || drafted.is_empty() {
        return Ok(dates);
    }

    let mut target_dates = HashSet::from([capture_local_date]);
    for reading in drafted {
        if let Some(raw) = reading.reading_date.as_deref().map(str::trim)
            && let Ok(parsed) = raw.parse::<Date>()
        {
            target_dates.insert(parsed);
        }
    }

    let ids: Vec<Uuid> = visible_kpis.iter().map(|k| k.id).collect();
    let date_list: Vec<Date> = target_dates.into_iter().collect();
    let readings = KpiReading::query()
        .filter(KpiReading::kpi_id.is_in(&ids) & KpiReading::reading_date.is_in(&date_list) & KpiReading::live())
        .get()
        .await?;
    for reading in readings {
        dates.insert((reading.kpi_id, reading.reading_date));
    }
    Ok(dates)
}

fn unit_label(unit: Unit) -> &'static str {
    match unit {
        Unit::Count => "count",
        Unit::Percent => "%",
        Unit::Sar => "SAR",
        Unit::Usd => "USD",
        Unit::Points => "points",
    }
}

#[allow(clippy::too_many_arguments)]
fn ground_voice_plan(
    capture: &VoiceCapture,
    capture_local_date: Date,
    output: VoicePlanOutput,
    context: &OpenContext,
    assignable_people: &[Person],
    existing_task_matches: &HashMap<String, ProposalWarningMatch>,
    active_committees: &[Committee],
    editable_committees: &[Committee],
    existing_decision_matches: &HashMap<Uuid, HashMap<String, ProposalWarningMatch>>,
    visible_kpis: &[Kpi],
    existing_kpi_reading_dates: &HashSet<(Uuid, Date)>,
    comment_targets: &[CommentTargetOption],
    workspace_tags: &[String],
) -> Vec<DraftProposal> {
    let mut drafts = Vec::new();
    let mut parent_note_index: Option<usize> = None;
    let mut parent_note_committee: Option<(Uuid, String)> = None;

    if capture.mode != VoiceCaptureMode::Task
        && let Some(planned_note) = output.note
        && let Some((draft, resolved_committee)) = ground_voice_note(
            planned_note,
            capture_local_date,
            capture.captured_at_uncertain,
            context.committee.as_ref(),
            active_committees,
            workspace_tags,
        )
    {
        parent_note_index = Some(drafts.len());
        parent_note_committee = resolved_committee;
        drafts.push(draft);
    }

    if capture.mode != VoiceCaptureMode::Note {
        for task in output.tasks {
            if let Some(draft) = ground_voice_task(
                task,
                capture.captured_at_uncertain,
                context.note_id,
                context.committee.as_ref(),
                parent_note_index,
                parent_note_committee.as_ref(),
                assignable_people,
                existing_task_matches,
                active_committees,
            ) {
                drafts.push(draft);
            }
        }

        for decision in output.decisions {
            if let Some(draft) = ground_voice_decision(
                decision,
                capture_local_date,
                capture.captured_at_uncertain,
                context.note_id,
                context.committee.as_ref(),
                parent_note_index,
                parent_note_committee.as_ref(),
                editable_committees,
                existing_decision_matches,
            ) {
                drafts.push(draft);
            }
        }

        for reading in output.kpi_readings {
            if let Some(draft) = ground_voice_kpi_reading(
                reading,
                capture_local_date,
                capture.captured_at_uncertain,
                visible_kpis,
                existing_kpi_reading_dates,
            ) {
                drafts.push(draft);
            }
        }

        for comment in output.comments {
            if let Some(draft) = ground_voice_comment(comment, comment_targets) {
                drafts.push(draft);
            }
        }
    }

    drafts
}

fn ground_voice_note(
    planned: PlannedVoiceNote,
    capture_local_date: Date,
    captured_at_uncertain: bool,
    context_committee: Option<&(Uuid, String)>,
    active_committees: &[Committee],
    workspace_tags: &[String],
) -> Option<(DraftProposal, Option<(Uuid, String)>)> {
    let title = planned.title.trim().to_owned();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return None;
    }

    let content = {
        let trimmed = planned.content.trim();
        (!trimmed.is_empty() && trimmed.chars().count() <= MAX_BODY_CHARS).then(|| trimmed.to_owned())
    };

    let mut warnings = Vec::new();
    let note_date = match planned
        .note_date
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => match raw.parse::<Date>() {
            Ok(parsed) => Some(parsed.to_string()),
            Err(_) => {
                warnings.push(ProposalWarning::code("unclear_date"));
                Some(capture_local_date.to_string())
            }
        },
        None => {
            if captured_at_uncertain {
                warnings.push(ProposalWarning::code("unclear_date"));
            }
            Some(capture_local_date.to_string())
        }
    };

    // Reuse canonical casing of existing workspace tags where applicable (max 5 tags).
    let canonical_by_lower: std::collections::HashMap<String, String> = workspace_tags
        .iter()
        .map(|tag| (tag.to_lowercase(), tag.clone()))
        .collect();
    let mut seen = HashSet::new();
    let mut tags = Vec::new();
    for raw in planned.tags {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.chars().count() > MAX_TAG_CHARS {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if !seen.insert(lower.clone()) {
            continue;
        }
        tags.push(
            canonical_by_lower
                .get(&lower)
                .cloned()
                .unwrap_or_else(|| trimmed.to_owned()),
        );
        if tags.len() >= NOTE_TAG_LIMIT {
            break;
        }
    }

    let (mut committee_id, mut committee_name) = proposals::resolve_committee_for_proposal(
        planned.committee_id.as_deref(),
        planned.committee_name.as_deref(),
        active_committees,
        &mut warnings,
    );
    if committee_id.is_none()
        && committee_name.is_none()
        && let Some((ctx_id, ctx_name)) = context_committee
    {
        committee_id = Some(*ctx_id);
        committee_name = Some(ctx_name.clone());
    }
    let resolved_committee = committee_id
        .zip(committee_name.as_ref())
        .map(|(id, name)| (id, name.clone()));

    let payload = CreateNoteProposalPayload {
        title,
        content,
        note_date,
        committee_id,
        committee_name,
        tags,
        evidence_timestamp_seconds: planned
            .evidence_timestamp_seconds
            .filter(|s| s.is_finite() && *s >= 0.0),
    };

    Some((
        DraftProposal {
            kind: ProposalKind::CreateNote,
            depends_on_id: None,
            depends_on_index: None,
            payload: serde_json::to_value(payload).unwrap_or_else(|_| json!({})),
            source_quote: proposals::clean_quote(&planned.source_quote),
            warnings,
        },
        resolved_committee,
    ))
}

#[allow(clippy::too_many_arguments)]
fn ground_voice_task(
    planned: PlannedVoiceTask,
    captured_at_uncertain: bool,
    context_note_id: Option<Uuid>,
    context_committee: Option<&(Uuid, String)>,
    parent_note_index: Option<usize>,
    parent_note_committee: Option<&(Uuid, String)>,
    assignable_people: &[Person],
    existing_task_matches: &HashMap<String, ProposalWarningMatch>,
    active_committees: &[Committee],
) -> Option<DraftProposal> {
    let title = planned.title.trim().to_owned();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return None;
    }

    let mut warnings = Vec::new();
    if let Some(existing) = existing_task_matches.get(&normalize(&title)) {
        warnings.push(ProposalWarning::with_matches(
            "possible_duplicate",
            vec![existing.clone()],
        ));
    }
    let (owner_id, owner_name) = proposals::resolve_owner_for_proposal(
        planned.owner_id.as_deref(),
        planned.owner_name.as_deref(),
        assignable_people,
        &mut warnings,
    );
    let (mut committee_id, mut committee_name) = proposals::resolve_committee_for_proposal(
        planned.committee_id.as_deref(),
        planned.committee_name.as_deref(),
        active_committees,
        &mut warnings,
    );

    let due_date = match planned
        .due_date
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) if !captured_at_uncertain => match raw.parse::<Date>() {
            Ok(parsed) => Some(parsed.to_string()),
            Err(_) => {
                warnings.push(ProposalWarning::code("unclear_date"));
                None
            }
        },
        Some(_) => {
            warnings.push(ProposalWarning::code("unclear_date"));
            None
        }
        None => {
            if planned.date_unclear {
                warnings.push(ProposalWarning::code("unclear_date"));
            }
            None
        }
    };

    let description = planned
        .description
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty() && value.chars().count() <= MAX_BODY_CHARS);

    let depends_on_index = if planned.link_to_note { parent_note_index } else { None };
    let source_note_id = if depends_on_index.is_none() {
        context_note_id
    } else {
        None
    };
    if committee_id.is_none() && committee_name.is_none() {
        let inherited = if depends_on_index.is_some() {
            parent_note_committee.or(context_committee)
        } else {
            context_committee
        };
        if let Some((parent_id, parent_name)) = inherited {
            committee_id = Some(*parent_id);
            committee_name = Some(parent_name.clone());
        }
    }

    let payload = TaskProposalPayload {
        title,
        description,
        owner_id,
        owner_name,
        due_date,
        priority: planned.priority.map(TaskPriority::from),
        source_note_id,
        committee_id,
        committee_name,
        evidence_timestamp_seconds: planned
            .evidence_timestamp_seconds
            .filter(|s| s.is_finite() && *s >= 0.0),
    };

    Some(DraftProposal {
        kind: ProposalKind::CreateTask,
        depends_on_id: None,
        depends_on_index,
        payload: serde_json::to_value(payload).unwrap_or_else(|_| json!({})),
        source_quote: proposals::clean_quote(&planned.source_quote),
        warnings,
    })
}

/// COMM-B09: grounds voice-extracted committee decisions strictly against committees the caller may update.
#[allow(clippy::too_many_arguments)]
fn ground_voice_decision(
    planned: PlannedVoiceDecision,
    capture_local_date: Date,
    captured_at_uncertain: bool,
    context_note_id: Option<Uuid>,
    context_committee: Option<&(Uuid, String)>,
    parent_note_index: Option<usize>,
    parent_note_committee: Option<&(Uuid, String)>,
    editable_committees: &[Committee],
    existing_decision_matches: &HashMap<Uuid, HashMap<String, ProposalWarningMatch>>,
) -> Option<DraftProposal> {
    if editable_committees.is_empty() {
        return None;
    }
    let title = planned.title.trim().to_owned();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return None;
    }

    let mut warnings = Vec::new();
    let (mut committee_id, mut committee_name) = proposals::resolve_committee_for_proposal(
        planned.committee_id.as_deref(),
        planned.committee_name.as_deref(),
        editable_committees,
        &mut warnings,
    );
    let inherited_committee = if planned.link_to_note && parent_note_index.is_some() {
        parent_note_committee.or(context_committee)
    } else {
        context_committee
    };
    if committee_id.is_none()
        && committee_name.is_none()
        && let Some((parent_id, parent_name)) = inherited_committee
        && editable_committees.iter().any(|c| c.id == *parent_id)
    {
        committee_id = Some(*parent_id);
        committee_name = Some(parent_name.clone());
    }

    // Never emit a formal decision proposal without an authorized, editable committee.
    let committee_id = committee_id?;

    if planned.tentative {
        warnings.push(ProposalWarning::code("tentative_proposal"));
    }

    if let Some(existing) = existing_decision_matches
        .get(&committee_id)
        .and_then(|by_norm| by_norm.get(&normalize(&title)))
    {
        warnings.push(ProposalWarning::with_matches(
            "possible_duplicate",
            vec![existing.clone()],
        ));
    }

    let decision_date = match planned
        .decision_date
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) if !captured_at_uncertain => match raw.parse::<Date>() {
            Ok(parsed) => Some(parsed.to_string()),
            Err(_) => {
                warnings.push(ProposalWarning::code("unclear_date"));
                Some(capture_local_date.to_string())
            }
        },
        Some(_) => {
            warnings.push(ProposalWarning::code("unclear_date"));
            Some(capture_local_date.to_string())
        }
        None => {
            if captured_at_uncertain {
                warnings.push(ProposalWarning::code("unclear_date"));
            }
            Some(capture_local_date.to_string())
        }
    };

    let rationale = planned
        .rationale
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty() && value.chars().count() <= MAX_BODY_CHARS);

    // A committee decision may only link to a note belonging to the same committee (COMM-B09).
    let note_matches_committee = parent_note_committee.is_some_and(|(id, _)| *id == committee_id);
    let depends_on_index = if planned.link_to_note && note_matches_committee {
        parent_note_index
    } else {
        None
    };
    let context_matches_committee = context_committee.is_some_and(|(id, _)| *id == committee_id);
    let source_note_id = if depends_on_index.is_none() && context_matches_committee {
        context_note_id
    } else {
        None
    };

    let payload = DecisionProposalPayload {
        committee_id,
        committee_name,
        title,
        rationale,
        decision_date,
        source_note_id,
        evidence_timestamp_seconds: planned
            .evidence_timestamp_seconds
            .filter(|s| s.is_finite() && *s >= 0.0),
    };

    Some(DraftProposal {
        kind: ProposalKind::CreateCommitteeDecision,
        depends_on_id: None,
        depends_on_index,
        payload: serde_json::to_value(payload).unwrap_or_else(|_| json!({})),
        source_quote: proposals::clean_quote(&planned.source_quote),
        warnings,
    })
}

/// KPIS-I01: grounds KPI readings with Western & Arabic-Indic numeral normalization and duplicate-date warnings.
fn ground_voice_kpi_reading(
    planned: PlannedVoiceKpiReading,
    capture_local_date: Date,
    captured_at_uncertain: bool,
    visible_kpis: &[Kpi],
    existing_kpi_reading_dates: &HashSet<(Uuid, Date)>,
) -> Option<DraftProposal> {
    if visible_kpis.is_empty() {
        return None;
    }

    let normalized_value = proposals::normalize_numerals(&planned.value);
    let parsed_value = normalized_value.parse::<Decimal>().ok()?;

    let mut warnings = Vec::new();
    let (kpi_id, kpi_name, kpi_unit) = proposals::resolve_kpi_for_proposal(
        planned.kpi_id.as_deref(),
        planned.kpi_name.as_deref(),
        visible_kpis,
        &mut warnings,
    );

    let parsed_date = match planned
        .reading_date
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) if !captured_at_uncertain => match raw.parse::<Date>() {
            Ok(parsed) => parsed,
            Err(_) => {
                warnings.push(ProposalWarning::code("unclear_date"));
                capture_local_date
            }
        },
        Some(_) => {
            warnings.push(ProposalWarning::code("unclear_date"));
            capture_local_date
        }
        None => {
            if captured_at_uncertain || planned.date_unclear {
                warnings.push(ProposalWarning::code("unclear_date"));
            }
            capture_local_date
        }
    };

    if let Some(id) = kpi_id
        && existing_kpi_reading_dates.contains(&(id, parsed_date))
    {
        warnings.push(ProposalWarning::code("duplicate_kpi_reading"));
    }

    let note = planned
        .note
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty() && value.chars().count() <= MAX_READING_NOTE_CHARS);

    let payload = KpiReadingProposalPayload {
        kpi_id,
        kpi_name,
        kpi_unit,
        reading_date: Some(parsed_date.to_string()),
        value: parsed_value.to_string(),
        note,
        overwrite: false,
        evidence_timestamp_seconds: planned
            .evidence_timestamp_seconds
            .filter(|s| s.is_finite() && *s >= 0.0),
    };

    Some(DraftProposal {
        kind: ProposalKind::CreateKpiReading,
        depends_on_id: None,
        depends_on_index: None,
        payload: serde_json::to_value(payload).unwrap_or_else(|_| json!({})),
        source_quote: proposals::clean_quote(&planned.source_quote),
        warnings,
    })
}

fn ground_voice_comment(planned: PlannedVoiceComment, targets: &[CommentTargetOption]) -> Option<DraftProposal> {
    let entity_type = match planned.entity_type.trim() {
        "task" => "task",
        "person" => "person",
        "kpi" => "kpi",
        _ => return None,
    };
    let body = planned.body.trim().to_owned();
    if body.is_empty() || body.chars().count() > MAX_COMMENT_CHARS {
        return None;
    }

    let mut warnings = Vec::new();
    let (entity_id, entity_label) = proposals::resolve_comment_target_for_proposal(
        entity_type,
        planned.entity_id.as_deref(),
        planned.entity_label.as_deref(),
        targets,
        &mut warnings,
    );

    let payload = CommentProposalPayload {
        entity_type: entity_type.to_owned(),
        entity_id,
        entity_label,
        body,
        evidence_timestamp_seconds: planned
            .evidence_timestamp_seconds
            .filter(|s| s.is_finite() && *s >= 0.0),
    };

    Some(DraftProposal {
        kind: ProposalKind::CreateComment,
        depends_on_id: None,
        depends_on_index: None,
        payload: serde_json::to_value(payload).unwrap_or_else(|_| json!({})),
        source_quote: proposals::clean_quote(&planned.source_quote),
        warnings,
    })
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
