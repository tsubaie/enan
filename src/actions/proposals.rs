use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

use laravel::ai::Agent;
use laravel::auth::Authorizable;
use laravel::context;
use laravel::db::{self, Json};
use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::ai_settings;
use crate::actions::audit;
use crate::actions::comments::{self, NewComment};
use crate::actions::committees::{self, DecisionWrite, NewCommitteeDecision};
use crate::actions::kpis::{self, NewReading};
use crate::actions::notes::{self, EditNote, NewNote};
use crate::actions::search;
use crate::actions::settings as settings_actions;
use crate::actions::tasks::{self, NewTask};
use crate::ai::agents::{NotePlanMode, NotePlanOutput, NotePlannerAgent, PlannedDecision, PlannedTag, PlannedTask};
use crate::ai::budget::{self, ReservationRequest, Settlement};
use crate::ai::capabilities;
use crate::ai::providers;
use crate::models::{
    AiModality, AiProposal, AiProposalPolicy, Committee, CommitteeDecision, CommitteePolicy, CommitteeStatus,
    DecisionStatus, Kpi, KpiPolicy, Note, NotePolicy, Person, ProposalKind, ProposalStatus, ProposalWarning,
    ProposalWarningMatch, Task, TaskPolicy, TaskPriority, TaskStatus, Unit, User, ViewerScope, VoiceCapture,
    VoiceCaptureStatus,
};
use crate::support::search::normalize;
use crate::support::tasks::today;

const MAX_OUTPUT_TOKENS: u32 = 4096;
const PROMPT_OVERHEAD_TOKENS: u64 = 1200;
const NOTE_TAG_LIMIT: usize = 5;
const MAX_TAG_CHARS: usize = 50;
const MAX_TITLE_CHARS: usize = 500;
const MAX_BODY_CHARS: usize = 50_000;
const MAX_COMMENT_CHARS: usize = 1000;
const MAX_READING_NOTE_CHARS: usize = 2000;
const MAX_READING_ABS: i64 = 9_999_999_999;
const DEFAULT_PROPOSAL_RETENTION_DAYS: i64 = 7;
const MAX_SEMANTIC_DUPLICATE_CHECKS: usize = 10;
const MAX_DUPLICATE_MATCHES: usize = 3;
const DUPLICATE_CHECK_BUDGET: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskProposalPayload {
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub owner_id: Option<Uuid>,
    #[serde(default)]
    pub owner_name: Option<String>,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub priority: Option<TaskPriority>,
    #[serde(default)]
    pub source_note_id: Option<Uuid>,
    #[serde(default)]
    pub committee_id: Option<Uuid>,
    #[serde(default)]
    pub committee_name: Option<String>,
    #[serde(default)]
    pub evidence_timestamp_seconds: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DecisionProposalPayload {
    pub committee_id: Uuid,
    #[serde(default)]
    pub committee_name: Option<String>,
    pub title: String,
    #[serde(default)]
    pub rationale: Option<String>,
    #[serde(default)]
    pub decision_date: Option<String>,
    #[serde(default)]
    pub source_note_id: Option<Uuid>,
    #[serde(default)]
    pub evidence_timestamp_seconds: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KpiReadingProposalPayload {
    #[serde(default)]
    pub kpi_id: Option<Uuid>,
    #[serde(default)]
    pub kpi_name: Option<String>,
    #[serde(default)]
    pub kpi_unit: Option<Unit>,
    #[serde(default)]
    pub reading_date: Option<String>,
    pub value: String,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default)]
    pub overwrite: bool,
    #[serde(default)]
    pub evidence_timestamp_seconds: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommentProposalPayload {
    pub entity_type: String,
    #[serde(default)]
    pub entity_id: Option<Uuid>,
    #[serde(default)]
    pub entity_label: Option<String>,
    pub body: String,
    #[serde(default)]
    pub evidence_timestamp_seconds: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CommentTargetOption {
    pub entity_type: String,
    pub id: Uuid,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TagSuggestion {
    pub name: String,
    pub is_existing: bool,
    pub selected: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NoteTagsProposalPayload {
    pub note_id: Uuid,
    pub tags: Vec<TagSuggestion>,
    #[serde(default)]
    pub remaining_slots: usize,
    #[serde(default)]
    pub current_tag_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateNoteProposalPayload {
    pub title: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub note_date: Option<String>,
    #[serde(default)]
    pub committee_id: Option<Uuid>,
    #[serde(default)]
    pub committee_name: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub evidence_timestamp_seconds: Option<f64>,
}

/// Serialized proposal card rendered by the pure Proposal Review UI (`AI-B07`).
#[derive(Clone, Debug, Serialize)]
pub struct ProposalCard {
    pub id: Uuid,
    pub run_id: Uuid,
    pub generation: i32,
    pub kind: ProposalKind,
    pub status: ProposalStatus,
    pub position: i32,
    pub depends_on_id: Option<Uuid>,
    pub payload: Value,
    pub source_quote: Option<String>,
    pub warnings: Vec<ProposalWarning>,
    pub default_selected: bool,
    pub result_entity_type: Option<String>,
    pub result_entity_id: Option<Uuid>,
}

impl From<AiProposal> for ProposalCard {
    fn from(proposal: AiProposal) -> Self {
        let default_selected =
            proposal.status == ProposalStatus::Pending && !has_blocking_warning(&proposal.warnings.0);
        Self {
            id: proposal.id,
            run_id: proposal.run_id,
            generation: proposal.generation,
            kind: proposal.kind,
            status: proposal.status,
            position: proposal.position,
            depends_on_id: proposal.depends_on_id,
            payload: proposal.payload.0,
            source_quote: proposal.source_quote,
            warnings: proposal.warnings.0,
            default_selected,
            result_entity_type: proposal.result_entity_type,
            result_entity_id: proposal.result_entity_id,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ProposalBatch {
    pub run_id: Uuid,
    pub generation: i32,
    pub source_revision: Option<i64>,
    pub proposals: Vec<ProposalCard>,
}

#[laravel::input]
#[derive(Clone, Debug)]
pub struct CommitItem {
    #[validate(required)]
    pub id: Uuid,
    pub payload: Option<Value>,
    pub source_revision: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct CommitInput {
    pub run_id: Uuid,
    pub items: Vec<CommitItem>,
    pub unlink_orphaned_children: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommittedItem {
    pub proposal_id: Uuid,
    pub kind: ProposalKind,
    pub entity_type: String,
    pub entity_id: Uuid,
}

#[derive(Clone, Debug, Serialize)]
pub struct CommitOutcome {
    pub committed: Vec<CommittedItem>,
    /// Updated note revisions after checkbox reconciliation or tag writes, so remaining
    /// pending proposals in the same run stay actionable without a forced re-draft.
    pub note_revisions: HashMap<Uuid, i64>,
}

/// AI-B06, AI-B07, AI-B08: generate grounded, reviewable task/decision/tag proposals for an editable note.
pub async fn draft_for_note(
    user: &User,
    note: &Note,
    revision: i64,
    mode: NotePlanMode,
) -> laravel::Result<ProposalBatch> {
    // AI-B06: content-only editors cannot suggest tags or create linked tasks/decisions through AI.
    user.authorize(NotePolicy::update, note).await?;

    if note.deleted_at.is_some() {
        invalid!(note => "trashed");
    }
    if note.revision != revision {
        invalid!(revision => "conflict");
    }

    let content = note
        .content
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned);
    let Some(content) = content else {
        invalid!(content => "empty");
    };

    let attempts = match providers::plan_attempts(AiModality::Text, Some(user), None).await? {
        Ok(attempts) => attempts,
        Err(refusal) => invalid!(ai => refusal.code()),
    };

    let estimated_input_tokens = (content.chars().count() as u64).div_ceil(2) + PROMPT_OVERHEAD_TOKENS;
    let max_cost_micros = attempts.iter().try_fold(0_u64, |sum, attempt| {
        capabilities::text_cost_micros(attempt.pricing, estimated_input_tokens, u64::from(MAX_OUTPUT_TOKENS))
            .map(|cost| sum.saturating_add(cost))
    });

    let generation = next_generation(user.id, AiProposal::SOURCE_NOTE, note.id, "note_plan").await?;
    let primary = &attempts[0];
    let reservation = match budget::reserve(ReservationRequest {
        actor_id: Some(user.id),
        capability: "note_plan".to_owned(),
        source_type: Some(AiProposal::SOURCE_NOTE.to_owned()),
        source_id: Some(note.id),
        source_revision: Some(note.revision),
        generation,
        provider: primary.provider.as_str().to_owned(),
        model: primary.model.clone(),
        destination_kind: primary.endpoint.destination_kind().to_owned(),
        destination_label: primary.endpoint.destination_label.clone(),
        max_cost_micros,
    })
    .await?
    {
        Ok(reservation) => reservation,
        Err(refusal) => invalid!(ai => refusal.code()),
    };

    let viewer = user.viewer_scope().await?;
    let workspace_today = today()?;

    let assignable_people = Person::query()
        .filter(Person::assignable())
        .order_by(Person::full_name)
        .order_by(Person::id)
        .get()
        .await?;

    let existing_tasks = note
        .tasks()
        .filter(Task::directly_visible_to(viewer))
        .order_by(Task::created_at)
        .order_by(Task::id)
        .get()
        .await?;

    let workspace_tags: Vec<String> = notes::tags(viewer).await?.into_iter().map(|entry| entry.tag).collect();

    let committee = match note.committee_id {
        Some(committee_id) => {
            Committee::query()
                .filter(Committee::id.eq(committee_id) & Committee::live())
                .filter(Committee::visible_to(viewer))
                .first()
                .await?
        }
        None => None,
    };
    let allow_decisions = match &committee {
        Some(committee) => user.can(CommitteePolicy::update, committee).await?,
        None => false,
    };
    let existing_decisions: Vec<CommitteeDecision> = match (&committee, allow_decisions) {
        (Some(committee), true) => {
            CommitteeDecision::query()
                .filter(CommitteeDecision::committee_id.eq(committee.id) & CommitteeDecision::live())
                .order_by(CommitteeDecision::decision_date.desc())
                .order_by(CommitteeDecision::id)
                .get()
                .await?
        }
        _ => Vec::new(),
    };

    let semantic_search_enabled = search::semantic_search_available_for(user).await.unwrap_or(false);
    let mut plan_output: Option<NotePlanOutput> = None;
    let total_attempts = attempts.len();

    for (index, attempt) in attempts.into_iter().enumerate() {
        let attempt_num = i32::try_from(index + 1).unwrap_or(i32::MAX);
        let is_last = index + 1 == total_attempts;

        let agent = NotePlannerAgent {
            user_id: user.id,
            semantic_search_enabled,
            note_search_approval: search::note_passage_approval(&attempt).await?,
            mode,
            note_id: note.id,
            viewer,
            committee_id: committee.as_ref().map(|item| item.id),
            committee_name: committee.as_ref().map(|item| item.name.clone()),
            allow_decisions,
            note_title: note.title.clone(),
            note_date: note.note_date,
            today: workspace_today,
            existing_tags: note.tags.0.clone(),
            workspace_tags: workspace_tags.clone(),
            existing_task_titles: existing_tasks.iter().map(|task| task.title.clone()).collect(),
            assignable_people: assignable_people
                .iter()
                .map(|person| (person.id, person.full_name.clone()))
                .collect(),
        };

        match agent
            .prompt(&content)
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
                        mode = mode.as_str(),
                        provider = attempt.provider.as_str(),
                        reason,
                        "Primary AI note planner failed; trying fallback"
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
                    mode = mode.as_str(),
                    provider = attempt.provider.as_str(),
                    reason,
                    "AI note planner failed"
                );
                invalid!(ai => reason);
            }
        }
    }

    let output = plan_output.unwrap_or_default();
    let active_committee_id = committee
        .as_ref()
        .filter(|item| item.status == CommitteeStatus::Active)
        .map(|item| item.id);
    let mut drafts = ground_note_plan(
        note,
        mode,
        output,
        &assignable_people,
        &existing_tasks,
        &workspace_tags,
        active_committee_id,
        committee.as_ref().filter(|_| allow_decisions),
        &existing_decisions,
    );
    if semantic_search_enabled {
        attach_semantic_duplicate_warnings(user, viewer, &mut drafts).await;
    }

    let mut batch = persist_generation(
        user.id,
        reservation.run_id,
        AiProposal::SOURCE_NOTE,
        note.id,
        Some(note.revision),
        generation,
        drafts,
    )
    .await?;
    title_duplicate_matches(viewer, &mut batch.proposals).await?;
    Ok(batch)
}

/// Lists the caller's latest non-expired proposal batch for a note (`AI-B07`, `AI-B08`).
pub async fn list_for_note(user: &User, note: &Note) -> laravel::Result<Option<ProposalBatch>> {
    user.authorize(NotePolicy::view, note).await?;

    let now: Timestamp = laravel::now().into();
    let latest_run: Option<AiProposal> = AiProposal::query()
        .filter(
            AiProposal::for_source(user.id, AiProposal::SOURCE_NOTE, note.id)
                & (AiProposal::status.eq(ProposalStatus::Pending) | AiProposal::status.eq(ProposalStatus::Approved)),
        )
        .order_by(AiProposal::generation.desc())
        .order_by(AiProposal::created_at.desc())
        .first()
        .await?;

    let Some(latest) = latest_run else {
        return Ok(None);
    };

    let rows = AiProposal::query()
        .filter(AiProposal::run_id.eq(latest.run_id) & AiProposal::owner_id.eq(user.id))
        .order_by(AiProposal::position)
        .order_by(AiProposal::id)
        .get()
        .await?;

    let mut proposals: Vec<ProposalCard> = rows
        .into_iter()
        .filter(|proposal| match proposal.status {
            ProposalStatus::Pending => !proposal.is_expired(now),
            ProposalStatus::Approved => true,
            _ => false,
        })
        .map(ProposalCard::from)
        .collect();

    if proposals.is_empty() {
        return Ok(None);
    }
    title_duplicate_matches(user.viewer_scope().await?, &mut proposals).await?;

    Ok(Some(ProposalBatch {
        run_id: latest.run_id,
        generation: latest.generation,
        source_revision: latest.source_revision,
        proposals,
    }))
}

/// Lists proposals for one or more private voice captures owned by `user` (`VOICE-B08`, `VOICE-B09`).
/// Preserves all `Approved` items across generations (so links to created records stay visible after re-drafts)
/// alongside unexpired `Pending` items from the latest generation.
pub async fn list_for_voice_captures(
    user: &User,
    capture_ids: &[Uuid],
) -> laravel::Result<HashMap<Uuid, Vec<ProposalCard>>> {
    if capture_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let now: Timestamp = laravel::now().into();
    let rows = AiProposal::query()
        .filter(
            AiProposal::owner_id.eq(user.id)
                & AiProposal::source_type.eq(AiProposal::SOURCE_VOICE_CAPTURE)
                & AiProposal::source_id.is_in(capture_ids)
                & (AiProposal::status.eq(ProposalStatus::Pending) | AiProposal::status.eq(ProposalStatus::Approved)),
        )
        .order_by(AiProposal::generation)
        .order_by(AiProposal::position)
        .order_by(AiProposal::id)
        .get()
        .await?;

    let mut by_capture: HashMap<Uuid, Vec<AiProposal>> = HashMap::new();
    for row in rows {
        by_capture.entry(row.source_id).or_default().push(row);
    }

    let mut result = HashMap::with_capacity(by_capture.len());
    for (capture_id, items) in by_capture {
        let latest_pending_gen = items
            .iter()
            .filter(|item| item.status == ProposalStatus::Pending && !item.is_expired(now))
            .map(|item| item.generation)
            .max();

        let cards: Vec<ProposalCard> = items
            .into_iter()
            .filter(|item| match item.status {
                ProposalStatus::Approved => true,
                ProposalStatus::Pending => !item.is_expired(now) && Some(item.generation) == latest_pending_gen,
                _ => false,
            })
            .map(ProposalCard::from)
            .collect();

        if !cards.is_empty() {
            result.insert(capture_id, cards);
        }
    }
    title_duplicate_matches(user.viewer_scope().await?, result.values_mut().flatten()).await?;

    Ok(result)
}

/// Marks a pending proposal as dismissed (`AI-B08`). Never affects already-approved items.
pub async fn dismiss(user: &User, proposal: &AiProposal) -> laravel::Result<()> {
    user.authorize(AiProposalPolicy::update, proposal).await?;

    match proposal.status {
        ProposalStatus::Pending => {
            AiProposal::query()
                .filter(AiProposal::id.eq(proposal.id) & AiProposal::pending())
                .update()
                .status(ProposalStatus::Dismissed)
                .await?;
            if proposal.source_type == AiProposal::SOURCE_VOICE_CAPTURE {
                crate::actions::voice_captures::sync_review_state(user.id, proposal.source_id).await?;
            }
            Ok(())
        }
        ProposalStatus::Dismissed => Ok(()),
        ProposalStatus::Approved => invalid!(proposal => "already_approved"),
        ProposalStatus::Superseded | ProposalStatus::Expired => invalid!(proposal => "stale"),
    }
}

/// AI-B08, AI-B09: lock selected proposals in consistent ID order, validate live policies,
/// revisions, dependencies, and typed fields, commit atomically with `audit_log.via = "AI"`,
/// and return deterministic IDs on idempotent replays.
pub async fn commit(user: &User, input: CommitInput) -> laravel::Result<CommitOutcome> {
    if !user.is_active {
        return Err(laravel::abort(403));
    }
    if !ai_settings::enabled().await? || !providers::allows(user).await? {
        return Err(laravel::abort(404));
    }
    if input.items.is_empty() {
        invalid!(items => "required");
    }

    let mut requested_by_id: HashMap<Uuid, CommitItem> = HashMap::with_capacity(input.items.len());
    for item in input.items {
        if requested_by_id.insert(item.id, item).is_some() {
            invalid!(items => "duplicate");
        }
    }

    let mut sorted_ids: Vec<Uuid> = requested_by_id.keys().copied().collect();
    sorted_ids.sort();

    let run_id = input.run_id;
    let unlink_orphaned_children = input.unlink_orphaned_children;

    let (outcome, voice_capture_ids) = db::transaction(async |_| {
        // Consistent lock ordering prevents deadlocks across concurrent two-tab approvals (AI-B09).
        let locked_rows = AiProposal::query()
            .filter(AiProposal::id.is_in(&sorted_ids))
            .order_by(AiProposal::id)
            .lock_for_update()
            .get()
            .await?;

        if locked_rows.len() != sorted_ids.len() {
            return Err(laravel::abort(404));
        }

        let mut selected: BTreeMap<Uuid, AiProposal> = BTreeMap::new();
        for proposal in locked_rows {
            if proposal.owner_id != user.id {
                return Err(laravel::abort(404));
            }
            if proposal.run_id != run_id {
                invalid!(run_id => "cross_run");
            }
            selected.insert(proposal.id, proposal);
        }

        let now: Timestamp = laravel::now().into();
        let all_already_approved = selected
            .values()
            .all(|proposal| proposal.status == ProposalStatus::Approved && proposal.result_entity_id.is_some());

        if all_already_approved {
            return Ok((
                CommitOutcome {
                    committed: sorted_ids
                        .iter()
                        .map(|id| committed_from_approved(&selected[id]))
                        .collect(),
                    note_revisions: HashMap::new(),
                },
                Vec::new(),
            ));
        }

        for proposal in selected.values() {
            match proposal.status {
                ProposalStatus::Pending => {
                    if proposal.is_expired(now) {
                        invalid!(proposal => "expired");
                    }
                }
                ProposalStatus::Approved if proposal.result_entity_id.is_some() => {}
                ProposalStatus::Superseded | ProposalStatus::Dismissed | ProposalStatus::Expired => {
                    invalid!(proposal => "stale");
                }
                ProposalStatus::Approved => invalid!(proposal => "invalid_state"),
            }
        }

        // Reject pending commits from runs superseded by a newer generation for the same source (AI-B08),
        // or voice captures currently being re-drafted, cancelled, or expired (VOICE-B07, VOICE-B09).
        let mut checked_sources: HashSet<(String, Uuid, i32)> = HashSet::new();
        for proposal in selected.values().filter(|item| item.status == ProposalStatus::Pending) {
            if checked_sources.insert((proposal.source_type.clone(), proposal.source_id, proposal.generation)) {
                let newer_exists = AiProposal::query()
                    .filter(
                        AiProposal::owner_id.eq(user.id)
                            & AiProposal::source_type.eq(&proposal.source_type)
                            & AiProposal::source_id.eq(proposal.source_id)
                            & AiProposal::generation.gt(proposal.generation),
                    )
                    .exists()
                    .await?;
                if newer_exists {
                    invalid!(run_id => "stale");
                }

                if proposal.source_type == AiProposal::SOURCE_VOICE_CAPTURE {
                    let Some(capture) = VoiceCapture::query()
                        .filter(VoiceCapture::id.eq(proposal.source_id) & VoiceCapture::owner_id.eq(user.id))
                        .first()
                        .await?
                    else {
                        invalid!(run_id => "stale");
                    };
                    if capture.is_transcript_expired(now)
                        || !matches!(
                            capture.status,
                            VoiceCaptureStatus::Ready | VoiceCaptureStatus::PartiallyReviewed
                        )
                    {
                        invalid!(run_id => "stale");
                    }
                }
            }
        }

        let run_proposals: HashMap<Uuid, AiProposal> = AiProposal::query()
            .filter(AiProposal::run_id.eq(run_id) & AiProposal::owner_id.eq(user.id))
            .get()
            .await?
            .into_iter()
            .map(|proposal| (proposal.id, proposal))
            .collect();

        let pending_ids: Vec<Uuid> = sorted_ids
            .iter()
            .copied()
            .filter(|id| selected[id].status == ProposalStatus::Pending)
            .collect();
        let execution_order =
            order_with_dependencies(&pending_ids, &selected, &run_proposals, unlink_orphaned_children)?;

        let mut results: HashMap<Uuid, CommittedItem> = HashMap::with_capacity(sorted_ids.len());
        for proposal in selected.values().filter(|item| item.status == ProposalStatus::Approved) {
            results.insert(proposal.id, committed_from_approved(proposal));
        }

        context::add_hidden(audit::VIA, "AI".to_owned());

        let mut promoted_by_note: HashMap<Uuid, Vec<String>> = HashMap::new();
        let mut touched_voice_captures: BTreeSet<Uuid> = BTreeSet::new();

        for proposal_id in execution_order {
            let proposal = &selected[&proposal_id];
            let override_item = &requested_by_id[&proposal_id];
            let resolved_parent = resolve_parent_entity(proposal, &results, &run_proposals);

            let (entity_type, entity_id, final_payload) =
                execute_proposal(user, proposal, override_item, resolved_parent, unlink_orphaned_children).await?;

            if proposal.source_type == AiProposal::SOURCE_VOICE_CAPTURE {
                touched_voice_captures.insert(proposal.source_id);
            }

            if proposal.kind == ProposalKind::CreateTask
                && let Ok(task_payload) = serde_json::from_value::<TaskProposalPayload>(final_payload.clone())
                && let Some(note_id) = task_payload.source_note_id
            {
                promoted_by_note.entry(note_id).or_default().push(task_payload.title);
            }

            AiProposal::query()
                .filter(AiProposal::id.eq(proposal.id) & AiProposal::pending())
                .update()
                .status(ProposalStatus::Approved)
                .payload(Json(final_payload))
                .result_entity_type(entity_type)
                .result_entity_id(entity_id)
                .committed_at(now)
                .await?;

            results.insert(
                proposal.id,
                CommittedItem {
                    proposal_id: proposal.id,
                    kind: proposal.kind,
                    entity_type: entity_type.to_owned(),
                    entity_id,
                },
            );
        }

        // AI-B07 (NOTES-B09 + NOTES-B25): convert any matching open `- [ ]` checkbox in the source note
        // to a plain bullet so the promoted linked task owns the single completion state.
        let mut note_revisions: HashMap<Uuid, i64> = HashMap::new();
        for (note_id, titles) in promoted_by_note {
            if let Some(new_revision) = reconcile_note_checkboxes(user, note_id, &titles).await? {
                note_revisions.insert(note_id, new_revision);
                AiProposal::query()
                    .filter(
                        AiProposal::run_id.eq(run_id)
                            & AiProposal::owner_id.eq(user.id)
                            & AiProposal::source_type.eq(AiProposal::SOURCE_NOTE)
                            & AiProposal::source_id.eq(note_id)
                            & AiProposal::pending(),
                    )
                    .update()
                    .source_revision(new_revision)
                    .await?;
            }
        }

        for item in results.values() {
            if item.kind == ProposalKind::NoteTags
                && let Some(note) = Note::find(item.entity_id).await?
            {
                note_revisions.insert(note.id, note.revision);
            }
        }

        Ok((
            CommitOutcome {
                committed: sorted_ids.iter().map(|id| results[id].clone()).collect(),
                note_revisions,
            },
            touched_voice_captures.into_iter().collect::<Vec<Uuid>>(),
        ))
    })
    .await?;

    // Sync voice capture review completion and immediate audio deletion only after DB commit (VOICE-B05, VOICE-B09).
    for capture_id in voice_capture_ids {
        crate::actions::voice_captures::sync_review_state(user.id, capture_id).await?;
    }

    Ok(outcome)
}

/// Persists a generation of proposals, superseding only prior `Pending` rows while preserving `Approved` ones (`AI-B08`).
pub async fn persist_generation(
    owner_id: Uuid,
    run_id: Uuid,
    source_type: &'static str,
    source_id: Uuid,
    source_revision: Option<i64>,
    generation: i32,
    drafts: Vec<DraftProposal>,
) -> laravel::Result<ProposalBatch> {
    let retention_days = settings_actions::whole("ai.transcript_retention_days")
        .await
        .ok()
        .and_then(|days| i64::try_from(days).ok())
        .unwrap_or(DEFAULT_PROPOSAL_RETENTION_DAYS)
        .max(1);
    let expires_at: Timestamp = laravel::now().plus(retention_days.days()).into();

    db::transaction(async |_| {
        let newer_exists = AiProposal::query()
            .filter(AiProposal::for_source(owner_id, source_type, source_id) & AiProposal::generation.gt(generation))
            .exists()
            .await?;
        if newer_exists {
            invalid!(generation => "stale");
        }

        AiProposal::query()
            .filter(
                AiProposal::for_source(owner_id, source_type, source_id)
                    & AiProposal::pending()
                    & AiProposal::generation.lt(generation),
            )
            .update()
            .status(ProposalStatus::Superseded)
            .await?;

        let mut created = Vec::with_capacity(drafts.len());
        let mut created_ids = Vec::with_capacity(drafts.len());
        for (position, draft) in drafts.into_iter().enumerate() {
            let depends_on_id = draft
                .depends_on_id
                .or_else(|| draft.depends_on_index.and_then(|idx| created_ids.get(idx).copied()));
            let proposal = create!(AiProposal {
                run_id,
                owner_id,
                source_type: source_type.to_owned(),
                source_id,
                source_revision,
                generation,
                kind: draft.kind,
                status: ProposalStatus::Pending,
                position: i32::try_from(position).unwrap_or(i32::MAX),
                depends_on_id,
                payload: Json(draft.payload),
                source_quote: draft.source_quote,
                warnings: Json(without_match_titles(draft.warnings)),
                expires_at: Some(expires_at),
            })
            .await?;
            created_ids.push(proposal.id);
            created.push(ProposalCard::from(proposal));
        }

        Ok(ProposalBatch {
            run_id,
            generation,
            source_revision,
            proposals: created,
        })
    })
    .await
}

fn without_match_titles(mut warnings: Vec<ProposalWarning>) -> Vec<ProposalWarning> {
    for item in warnings.iter_mut().flat_map(|warning| &mut warning.matches) {
        item.title.clear();
    }
    warnings
}

pub struct DraftProposal {
    pub kind: ProposalKind,
    pub depends_on_id: Option<Uuid>,
    pub depends_on_index: Option<usize>,
    pub payload: Value,
    pub source_quote: Option<String>,
    pub warnings: Vec<ProposalWarning>,
}

/// Converts matching open `- [ ] <title>` lines in Markdown to `- <title>` so a promoted linked task
/// owns the single completion state (`AI-B07`, `NOTES-B09`, `NOTES-B25`).
pub fn reconcile_promoted_checkboxes(markdown: &str, promoted_titles: &[String]) -> Option<String> {
    if promoted_titles.is_empty() || !markdown.contains("[ ]") {
        return None;
    }

    let targets: HashSet<String> = promoted_titles
        .iter()
        .map(|title| normalize(title))
        .filter(|title| !title.is_empty())
        .collect();
    if targets.is_empty() {
        return None;
    }

    let mut changed = false;
    let lines: Vec<String> = markdown
        .split('\n')
        .map(|line| {
            let trimmed_start = line.trim_start();
            let indent = &line[..line.len() - trimmed_start.len()];
            for marker in ["- [ ] ", "* [ ] ", "+ [ ] "] {
                if let Some(rest) = trimmed_start.strip_prefix(marker) {
                    let bullet = &marker[..2];
                    let candidate = normalize(rest);
                    if targets
                        .iter()
                        .any(|target| candidate == *target || candidate.starts_with(&format!("{target} ")))
                    {
                        changed = true;
                        return format!("{indent}{bullet}{rest}");
                    }
                }
            }
            line.to_owned()
        })
        .collect();

    changed.then(|| lines.join("\n"))
}

pub async fn next_voice_generation(owner_id: Uuid, capture_id: Uuid) -> laravel::Result<i32> {
    next_generation(owner_id, AiProposal::SOURCE_VOICE_CAPTURE, capture_id, "voice_plan").await
}

async fn next_generation(
    owner_id: Uuid,
    source_type: &'static str,
    source_id: Uuid,
    capability: &'static str,
) -> laravel::Result<i32> {
    #[derive(db::FromRow)]
    struct MaxGen {
        max_gen: i32,
    }

    let row = db::query!(
        "SELECT GREATEST(
            COALESCE((SELECT MAX(generation) FROM ai_proposals WHERE owner_id = {owner_id} AND source_type = {source_type} AND source_id = {source_id}), 0),
            COALESCE((SELECT MAX(generation) FROM ai_runs WHERE actor_id = {owner_id} AND source_type = {source_type} AND source_id = {source_id} AND capability = {capability}), 0)
         )::INT AS max_gen"
    )
    .select_one_as::<MaxGen>()
    .await?;

    Ok(row.map_or(1, |value| value.max_gen.saturating_add(1)))
}

fn merge_duplicate_matches(warnings: &mut Vec<ProposalWarning>, matches: Vec<ProposalWarningMatch>) {
    if matches.is_empty() {
        return;
    }
    if let Some(existing) = warnings.iter_mut().find(|w| w.code == "possible_duplicate") {
        for item in matches {
            if existing.matches.len() >= MAX_DUPLICATE_MATCHES {
                break;
            }
            if !existing.matches.iter().any(|m| m.id == item.id) {
                existing.matches.push(item);
            }
        }
    } else {
        warnings.push(ProposalWarning::with_matches(
            "possible_duplicate",
            matches.into_iter().take(MAX_DUPLICATE_MATCHES).collect(),
        ));
    }
}

/// Checks drafted task and committee-decision proposals against visible workspace embeddings and
/// attaches `possible_duplicate` warnings with matching existing record references (`#187 Stage 5`).
/// The warning is optional, so a failed or slow lookup stops the checks and never loses the drafts.
pub async fn attach_semantic_duplicate_warnings(
    user: &User,
    viewer: Option<ViewerScope>,
    drafts: &mut [DraftProposal],
) {
    Box::pin(async move {
        let started = Instant::now();
        let checkable = drafts.iter_mut().filter(|draft| {
            matches!(
                draft.kind,
                ProposalKind::CreateTask | ProposalKind::CreateCommitteeDecision
            )
        });

        for draft in checkable.take(MAX_SEMANTIC_DUPLICATE_CHECKS) {
            if started.elapsed() >= DUPLICATE_CHECK_BUDGET {
                break;
            }
            match semantic_duplicates(user, viewer, draft).await {
                Ok(matches) => merge_duplicate_matches(&mut draft.warnings, matches),
                Err(error) => {
                    tracing::warn!(%error, "Duplicate check failed; keeping the drafts without it");
                    break;
                }
            }
        }
    })
    .await;
}

async fn semantic_duplicates(
    user: &User,
    viewer: Option<ViewerScope>,
    draft: &DraftProposal,
) -> laravel::Result<Vec<ProposalWarningMatch>> {
    let Some(title) = draft.payload.get("title").and_then(Value::as_str) else {
        return Ok(Vec::new());
    };
    let limit = MAX_DUPLICATE_MATCHES as u64;

    if draft.kind == ProposalKind::CreateTask {
        let related = search::find_related_tasks(user, viewer, title, true, true, limit).await?;
        return Ok(related
            .into_iter()
            .map(|task| ProposalWarningMatch::task(task.id, task.title))
            .collect());
    }

    let committee_id = draft
        .payload
        .get("committee_id")
        .and_then(Value::as_str)
        .and_then(|raw| raw.parse::<Uuid>().ok());
    let related = search::find_related_decisions(user, viewer, title, committee_id, true, limit).await?;
    Ok(related
        .into_iter()
        .map(|decision| {
            ProposalWarningMatch::decision(
                decision.id,
                decision.committee_id,
                &decision.reference_code,
                &decision.title,
            )
        })
        .collect())
}

/// Titles each duplicate match from the record as this viewer may see it now, and drops the rest.
async fn title_duplicate_matches<'a>(
    viewer: Option<ViewerScope>,
    cards: impl IntoIterator<Item = &'a mut ProposalCard>,
) -> laravel::Result<()> {
    let mut warnings: Vec<&mut ProposalWarning> = cards
        .into_iter()
        .flat_map(|card| card.warnings.iter_mut())
        .filter(|warning| !warning.matches.is_empty())
        .collect();
    let (tasks, decisions): (Vec<_>, Vec<_>) = warnings
        .iter()
        .flat_map(|warning| &warning.matches)
        .partition(|item| item.entity_type == "task");
    let task_ids: Vec<Uuid> = tasks.iter().map(|item| item.id).collect();
    let decision_ids: Vec<Uuid> = decisions.iter().map(|item| item.id).collect();

    let mut found: HashMap<Uuid, ProposalWarningMatch> = HashMap::new();
    if !task_ids.is_empty() {
        let tasks = Task::query()
            .filter(Task::id.is_in(&task_ids) & Task::live())
            .filter(Task::directly_visible_to(viewer))
            .get()
            .await?;
        found.extend(
            tasks
                .into_iter()
                .map(|task| (task.id, ProposalWarningMatch::task(task.id, task.title))),
        );
    }
    if !decision_ids.is_empty() {
        let decisions = CommitteeDecision::query()
            .filter(CommitteeDecision::id.is_in(&decision_ids) & CommitteeDecision::live())
            .with_required_where(
                CommitteeDecision::committee,
                db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
            )
            .get()
            .await?;
        found.extend(decisions.into_iter().map(|decision| {
            let item = ProposalWarningMatch::decision(
                decision.id,
                decision.committee_id,
                &decision.reference_code,
                &decision.title,
            );
            (decision.id, item)
        }));
    }

    for warning in &mut warnings {
        warning.matches = warning
            .matches
            .iter()
            .filter_map(|item| found.get(&item.id).cloned())
            .collect();
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn ground_note_plan(
    note: &Note,
    mode: NotePlanMode,
    output: NotePlanOutput,
    assignable_people: &[Person],
    existing_tasks: &[Task],
    workspace_tags: &[String],
    active_committee_id: Option<Uuid>,
    committee: Option<&Committee>,
    existing_decisions: &[CommitteeDecision],
) -> Vec<DraftProposal> {
    let mut drafts = Vec::new();

    if matches!(
        mode,
        NotePlanMode::ExtractTasksAndDecisions | NotePlanMode::MinutesFollowUps
    ) {
        let mut existing_task_matches: HashMap<String, ProposalWarningMatch> = HashMap::new();
        for task in existing_tasks {
            let norm = normalize(&task.title);
            if !norm.is_empty() {
                existing_task_matches
                    .entry(norm)
                    .or_insert_with(|| ProposalWarningMatch::task(task.id, task.title.clone()));
            }
        }

        for task in output.tasks {
            if let Some(draft) = ground_task(
                note,
                task,
                assignable_people,
                &existing_task_matches,
                active_committee_id,
            ) {
                drafts.push(draft);
            }
        }

        if let Some(committee) = committee {
            let mut existing_decision_matches: HashMap<String, ProposalWarningMatch> = HashMap::new();
            for decision in existing_decisions {
                let norm = normalize(&decision.title);
                if !norm.is_empty() {
                    existing_decision_matches.entry(norm).or_insert_with(|| {
                        ProposalWarningMatch::decision(
                            decision.id,
                            decision.committee_id,
                            &decision.reference_code,
                            &decision.title,
                        )
                    });
                }
            }

            for decision in output.decisions {
                if let Some(draft) = ground_decision(note, committee, decision, &existing_decision_matches) {
                    drafts.push(draft);
                }
            }
        }
    }

    if matches!(mode, NotePlanMode::SuggestTags | NotePlanMode::MinutesFollowUps)
        && let Some(draft) = ground_tags(note, output.tags, workspace_tags)
    {
        drafts.push(draft);
    }

    drafts
}

fn ground_task(
    note: &Note,
    planned: PlannedTask,
    assignable_people: &[Person],
    existing_task_matches: &HashMap<String, ProposalWarningMatch>,
    active_committee_id: Option<Uuid>,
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

    let (owner_id, owner_name) = resolve_owner(
        planned.owner_id.as_deref(),
        planned.owner_name.as_deref(),
        assignable_people,
        &mut warnings,
    );

    let due_date = match planned
        .due_date
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => match raw.parse::<Date>() {
            Ok(parsed) => Some(parsed.to_string()),
            Err(_) => {
                warnings.push(ProposalWarning::code("unclear_date"));
                None
            }
        },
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

    let payload = TaskProposalPayload {
        title,
        description,
        owner_id,
        owner_name,
        due_date,
        priority: planned.priority.map(TaskPriority::from),
        source_note_id: Some(note.id),
        // COMM-I03 / COMM-B03: never carry an archived or trashed committee onto a new task.
        committee_id: active_committee_id,
        committee_name: None,
        evidence_timestamp_seconds: None,
    };

    Some(DraftProposal {
        kind: ProposalKind::CreateTask,
        depends_on_id: None,
        depends_on_index: None,
        payload: serde_json::to_value(payload).unwrap_or_else(|_| json!({})),
        source_quote: clean_quote(&planned.source_quote),
        warnings,
    })
}

fn ground_decision(
    note: &Note,
    committee: &Committee,
    planned: PlannedDecision,
    existing_decision_matches: &HashMap<String, ProposalWarningMatch>,
) -> Option<DraftProposal> {
    let title = planned.title.trim().to_owned();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return None;
    }

    let mut warnings = Vec::new();
    if planned.tentative {
        warnings.push(ProposalWarning::code("tentative_proposal"));
    }
    if let Some(existing) = existing_decision_matches.get(&normalize(&title)) {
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
        Some(raw) => match raw.parse::<Date>() {
            Ok(parsed) => Some(parsed.to_string()),
            Err(_) => {
                warnings.push(ProposalWarning::code("unclear_date"));
                Some(note.note_date.to_string())
            }
        },
        None => Some(note.note_date.to_string()),
    };

    let rationale = planned
        .rationale
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty() && value.chars().count() <= MAX_BODY_CHARS);

    let payload = DecisionProposalPayload {
        committee_id: committee.id,
        committee_name: Some(committee.name.clone()),
        title,
        rationale,
        decision_date,
        source_note_id: Some(note.id),
        evidence_timestamp_seconds: None,
    };

    Some(DraftProposal {
        kind: ProposalKind::CreateCommitteeDecision,
        depends_on_id: None,
        depends_on_index: None,
        payload: serde_json::to_value(payload).unwrap_or_else(|_| json!({})),
        source_quote: clean_quote(&planned.source_quote),
        warnings,
    })
}

fn ground_tags(note: &Note, planned_tags: Vec<PlannedTag>, workspace_tags: &[String]) -> Option<DraftProposal> {
    let current_lower: HashSet<String> = note.tags.0.iter().map(|tag| tag.to_lowercase()).collect();
    let workspace_by_lower: HashMap<String, &String> =
        workspace_tags.iter().map(|tag| (tag.to_lowercase(), tag)).collect();

    let remaining_slots = NOTE_TAG_LIMIT.saturating_sub(note.tags.0.len());
    let mut seen: HashSet<String> = HashSet::new();
    let mut suggestions = Vec::new();
    let mut quotes = Vec::new();

    for planned in planned_tags {
        let trimmed = planned.name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > MAX_TAG_CHARS {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if current_lower.contains(&lower) || !seen.insert(lower.clone()) {
            continue;
        }

        let (canonical, is_existing) = match workspace_by_lower.get(&lower) {
            Some(existing) => ((*existing).clone(), true),
            None => (trimmed.to_owned(), false),
        };
        let selected = suggestions.len() < remaining_slots;
        suggestions.push(TagSuggestion {
            name: canonical,
            is_existing,
            selected,
        });
        if let Some(quote) = clean_quote(&planned.source_quote) {
            quotes.push(quote);
        }
    }

    if suggestions.is_empty() {
        return None;
    }

    let mut warnings = Vec::new();
    if remaining_slots == 0 {
        warnings.push(ProposalWarning::code("tag_cap_reached"));
    }

    let payload = NoteTagsProposalPayload {
        note_id: note.id,
        tags: suggestions,
        remaining_slots,
        current_tag_count: note.tags.0.len(),
    };

    Some(DraftProposal {
        kind: ProposalKind::NoteTags,
        depends_on_id: None,
        depends_on_index: None,
        payload: serde_json::to_value(payload).unwrap_or_else(|_| json!({})),
        source_quote: (!quotes.is_empty()).then(|| quotes.join(" · ")),
        warnings,
    })
}

pub fn resolve_owner_for_proposal(
    owner_id: Option<&str>,
    owner_name: Option<&str>,
    assignable_people: &[Person],
    warnings: &mut Vec<ProposalWarning>,
) -> (Option<Uuid>, Option<String>) {
    resolve_owner(owner_id, owner_name, assignable_people, warnings)
}

pub fn resolve_committee_for_proposal(
    committee_id: Option<&str>,
    committee_name: Option<&str>,
    committees: &[Committee],
    warnings: &mut Vec<ProposalWarning>,
) -> (Option<Uuid>, Option<String>) {
    if let Some(raw_id) = committee_id.map(str::trim).filter(|value| !value.is_empty())
        && let Ok(parsed) = raw_id.parse::<Uuid>()
        && let Some(committee) = committees.iter().find(|committee| committee.id == parsed)
    {
        return (Some(committee.id), Some(committee.name.clone()));
    }

    let Some(name) = committee_name.map(str::trim).filter(|value| !value.is_empty()) else {
        return (None, None);
    };

    let needle = normalize(name);
    if needle.is_empty() {
        return (None, None);
    }
    let exact: Vec<&Committee> = committees
        .iter()
        .filter(|committee| normalize(&committee.name) == needle)
        .collect();
    if exact.len() == 1 {
        return (Some(exact[0].id), Some(exact[0].name.clone()));
    }
    if exact.len() > 1 {
        warnings.push(ProposalWarning::with_candidates(
            "ambiguous_committee",
            exact.iter().take(5).map(|c| c.name.clone()).collect(),
        ));
        return (None, Some(name.to_owned()));
    }

    let partial: Vec<&Committee> = committees
        .iter()
        .filter(|committee| committee_words_match(&needle, &normalize(&committee.name)))
        .collect();
    match partial.len() {
        1 => return (Some(partial[0].id), Some(partial[0].name.clone())),
        n if n > 1 => {
            warnings.push(ProposalWarning::with_candidates(
                "ambiguous_committee",
                partial.iter().take(5).map(|c| c.name.clone()).collect(),
            ));
            return (None, Some(name.to_owned()));
        }
        _ => {}
    }

    let fuzzy: Vec<&Committee> = committees
        .iter()
        .filter(|committee| fuzzy_committee_matches(&needle, &normalize(&committee.name)))
        .collect();
    match fuzzy.len() {
        1 => (Some(fuzzy[0].id), Some(fuzzy[0].name.clone())),
        n if n > 1 => {
            warnings.push(ProposalWarning::with_candidates(
                "ambiguous_committee",
                fuzzy.iter().take(5).map(|c| c.name.clone()).collect(),
            ));
            (None, Some(name.to_owned()))
        }
        _ => {
            warnings.push(ProposalWarning::code("unknown_committee"));
            (None, Some(name.to_owned()))
        }
    }
}

fn is_generic_committee_word(word: &str) -> bool {
    matches!(
        word,
        "committee"
            | "council"
            | "the"
            | "of"
            | "for"
            | "and"
            | "لجنه"
            | "اللجنه"
            | "لجنة"
            | "اللجنة"
            | "مجلس"
            | "المجلس"
    )
}

fn committee_words_match(needle: &str, candidate: &str) -> bool {
    let needle_words: Vec<&str> = needle
        .split_whitespace()
        .filter(|word| !is_generic_committee_word(word))
        .collect();
    let candidate_words: Vec<&str> = candidate
        .split_whitespace()
        .filter(|word| !is_generic_committee_word(word))
        .collect();
    if needle_words.is_empty() || candidate_words.is_empty() {
        return false;
    }

    let (shorter, longer) = if needle_words.len() <= candidate_words.len() {
        (&needle_words, &candidate_words)
    } else {
        (&candidate_words, &needle_words)
    };
    shorter.iter().all(|word| longer.contains(word))
}

fn fuzzy_committee_matches(needle: &str, candidate: &str) -> bool {
    let needle_words: Vec<&str> = needle.split_whitespace().collect();
    let candidate_words: Vec<&str> = candidate.split_whitespace().collect();
    if needle_words.is_empty() || needle_words.len() != candidate_words.len() {
        return false;
    }

    needle_words
        .iter()
        .zip(&candidate_words)
        .all(|(a, b)| close_token(a, b, 2))
}

/// Converts Western, Arabic-Indic (`٠`–`٩`), and Extended Arabic-Indic (`۰`–`۹`) numerals and
/// decimal separators (`٫`) into a canonical ASCII numeric string parseable by `Decimal`.
pub fn normalize_numerals(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.trim().chars() {
        match ch {
            '٠'..='٩' => out.push((b'0' + (ch as u32 - '٠' as u32) as u8) as char),
            '۰'..='۹' => out.push((b'0' + (ch as u32 - '۰' as u32) as u8) as char),
            '٫' => out.push('.'),
            ',' | '٬' | '_' | ' ' | '\u{00a0}' | '%' | '٪' => {}
            '−' | '–' => out.push('-'),
            other => out.push(other),
        }
    }
    out
}

pub fn resolve_kpi_for_proposal(
    kpi_id: Option<&str>,
    kpi_name: Option<&str>,
    kpis: &[Kpi],
    warnings: &mut Vec<ProposalWarning>,
) -> (Option<Uuid>, Option<String>, Option<Unit>) {
    if let Some(raw_id) = kpi_id.map(str::trim).filter(|value| !value.is_empty())
        && let Ok(parsed) = raw_id.parse::<Uuid>()
        && let Some(kpi) = kpis.iter().find(|kpi| kpi.id == parsed)
    {
        return (Some(kpi.id), Some(kpi.name.clone()), Some(kpi.unit));
    }

    let Some(name) = kpi_name.map(str::trim).filter(|value| !value.is_empty()) else {
        warnings.push(ProposalWarning::code("unknown_kpi"));
        return (None, None, None);
    };

    let needle = normalize(name);
    if needle.is_empty() {
        warnings.push(ProposalWarning::code("unknown_kpi"));
        return (None, None, None);
    }

    let exact: Vec<&Kpi> = kpis.iter().filter(|kpi| normalize(&kpi.name) == needle).collect();
    if exact.len() == 1 {
        return (Some(exact[0].id), Some(exact[0].name.clone()), Some(exact[0].unit));
    }
    if exact.len() > 1 {
        warnings.push(ProposalWarning::with_candidates(
            "ambiguous_kpi",
            exact.iter().take(5).map(|k| k.name.clone()).collect(),
        ));
        return (None, Some(name.to_owned()), None);
    }

    let partial: Vec<&Kpi> = kpis
        .iter()
        .filter(|kpi| entity_words_match(&needle, &normalize(&kpi.name)))
        .collect();
    match partial.len() {
        1 => {
            return (
                Some(partial[0].id),
                Some(partial[0].name.clone()),
                Some(partial[0].unit),
            );
        }
        n if n > 1 => {
            warnings.push(ProposalWarning::with_candidates(
                "ambiguous_kpi",
                partial.iter().take(5).map(|k| k.name.clone()).collect(),
            ));
            return (None, Some(name.to_owned()), None);
        }
        _ => {}
    }

    let fuzzy: Vec<&Kpi> = kpis
        .iter()
        .filter(|kpi| fuzzy_committee_matches(&needle, &normalize(&kpi.name)))
        .collect();
    match fuzzy.len() {
        1 => (Some(fuzzy[0].id), Some(fuzzy[0].name.clone()), Some(fuzzy[0].unit)),
        n if n > 1 => {
            warnings.push(ProposalWarning::with_candidates(
                "ambiguous_kpi",
                fuzzy.iter().take(5).map(|k| k.name.clone()).collect(),
            ));
            (None, Some(name.to_owned()), None)
        }
        _ => {
            warnings.push(ProposalWarning::code("unknown_kpi"));
            (None, Some(name.to_owned()), None)
        }
    }
}

pub fn resolve_comment_target_for_proposal(
    entity_type: &str,
    entity_id: Option<&str>,
    entity_label: Option<&str>,
    targets: &[CommentTargetOption],
    warnings: &mut Vec<ProposalWarning>,
) -> (Option<Uuid>, Option<String>) {
    let scoped: Vec<&CommentTargetOption> = targets
        .iter()
        .filter(|target| target.entity_type == entity_type)
        .collect();

    if let Some(raw_id) = entity_id.map(str::trim).filter(|value| !value.is_empty())
        && let Ok(parsed) = raw_id.parse::<Uuid>()
        && let Some(target) = scoped.iter().find(|target| target.id == parsed)
    {
        return (Some(target.id), Some(target.label.clone()));
    }

    let Some(label) = entity_label.map(str::trim).filter(|value| !value.is_empty()) else {
        warnings.push(ProposalWarning::code("unknown_comment_target"));
        return (None, None);
    };

    let needle = normalize(label);
    if needle.is_empty() {
        warnings.push(ProposalWarning::code("unknown_comment_target"));
        return (None, None);
    }

    let exact: Vec<&&CommentTargetOption> = scoped
        .iter()
        .filter(|target| normalize(&target.label) == needle)
        .collect();
    if exact.len() == 1 {
        return (Some(exact[0].id), Some(exact[0].label.clone()));
    }

    let partial: Vec<&&CommentTargetOption> = scoped
        .iter()
        .filter(|target| entity_words_match(&needle, &normalize(&target.label)))
        .collect();
    match partial.len() {
        1 => return (Some(partial[0].id), Some(partial[0].label.clone())),
        n if n > 1 => {
            warnings.push(ProposalWarning::with_candidates(
                "ambiguous_comment_target",
                partial.iter().take(5).map(|t| t.label.clone()).collect(),
            ));
            return (None, Some(label.to_owned()));
        }
        _ => {}
    }

    let fuzzy: Vec<&&CommentTargetOption> = scoped
        .iter()
        .filter(|target| fuzzy_committee_matches(&needle, &normalize(&target.label)))
        .collect();
    match fuzzy.len() {
        1 => (Some(fuzzy[0].id), Some(fuzzy[0].label.clone())),
        n if n > 1 => {
            warnings.push(ProposalWarning::with_candidates(
                "ambiguous_comment_target",
                fuzzy.iter().take(5).map(|t| t.label.clone()).collect(),
            ));
            (None, Some(label.to_owned()))
        }
        _ => {
            warnings.push(ProposalWarning::code("unknown_comment_target"));
            (None, Some(label.to_owned()))
        }
    }
}

fn entity_words_match(needle: &str, candidate: &str) -> bool {
    let generic = |word: &str| {
        matches!(
            word,
            "the" | "of" | "for" | "and" | "on" | "to" | "kpi" | "task" | "مؤشر" | "مهمة" | "مهمه"
        )
    };
    let needle_words: Vec<&str> = needle.split_whitespace().filter(|w| !generic(w)).collect();
    let candidate_words: Vec<&str> = candidate.split_whitespace().filter(|w| !generic(w)).collect();
    if needle_words.is_empty() || candidate_words.is_empty() {
        return false;
    }

    let (shorter, longer) = if needle_words.len() <= candidate_words.len() {
        (&needle_words, &candidate_words)
    } else {
        (&candidate_words, &needle_words)
    };
    shorter.iter().all(|word| longer.contains(word))
}

fn resolve_owner(
    owner_id: Option<&str>,
    owner_name: Option<&str>,
    assignable_people: &[Person],
    warnings: &mut Vec<ProposalWarning>,
) -> (Option<Uuid>, Option<String>) {
    if let Some(raw_id) = owner_id.map(str::trim).filter(|value| !value.is_empty())
        && let Ok(parsed) = raw_id.parse::<Uuid>()
        && let Some(person) = assignable_people.iter().find(|person| person.id == parsed)
    {
        return (Some(person.id), Some(person.full_name.clone()));
    }

    let Some(name) = owner_name.map(str::trim).filter(|value| !value.is_empty()) else {
        return (None, None);
    };

    let needle = normalize(name);
    if needle.is_empty() {
        return (None, None);
    }
    let exact: Vec<&Person> = assignable_people
        .iter()
        .filter(|person| {
            normalize(&person.full_name) == needle
                || person
                    .display_name
                    .as_deref()
                    .is_some_and(|display| normalize(display) == needle)
        })
        .collect();

    if exact.len() == 1 {
        return (Some(exact[0].id), Some(exact[0].full_name.clone()));
    }
    if exact.len() > 1 {
        warnings.push(ProposalWarning::with_candidates(
            "ambiguous_owner",
            exact.iter().map(|person| person.full_name.clone()).collect(),
        ));
        return (None, Some(name.to_owned()));
    }

    let partial: Vec<&Person> = assignable_people
        .iter()
        .filter(|person| {
            let full = normalize(&person.full_name);
            full.split_whitespace().any(|word| word == needle) || full.contains(&needle)
        })
        .collect();

    match partial.len() {
        1 => (Some(partial[0].id), Some(partial[0].full_name.clone())),
        n if n > 1 => {
            warnings.push(ProposalWarning::with_candidates(
                "ambiguous_owner",
                partial.iter().take(5).map(|person| person.full_name.clone()).collect(),
            ));
            (None, Some(name.to_owned()))
        }
        _ => {
            // VOICE-B08: tolerate minor 1-2 char STT phonetic slips (e.g. السباعي <-> السبيعي)
            // without guessing across genuinely ambiguous names.
            let fuzzy: Vec<&Person> = assignable_people
                .iter()
                .filter(|person| {
                    fuzzy_name_matches(&needle, &normalize(&person.full_name))
                        || person
                            .display_name
                            .as_deref()
                            .is_some_and(|display| fuzzy_name_matches(&needle, &normalize(display)))
                })
                .collect();

            match fuzzy.len() {
                1 => (Some(fuzzy[0].id), Some(fuzzy[0].full_name.clone())),
                n if n > 1 => {
                    warnings.push(ProposalWarning::with_candidates(
                        "ambiguous_owner",
                        fuzzy.iter().take(5).map(|person| person.full_name.clone()).collect(),
                    ));
                    (None, Some(name.to_owned()))
                }
                _ => {
                    let needle_words: Vec<&str> = needle.split_whitespace().collect();
                    let first_name_matches: Vec<&Person> = if needle_words.len() >= 2 {
                        assignable_people
                            .iter()
                            .filter(|person| {
                                normalize(&person.full_name)
                                    .split_whitespace()
                                    .next()
                                    .is_some_and(|first| first == needle_words[0])
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };

                    if !first_name_matches.is_empty() {
                        warnings.push(ProposalWarning::with_candidates(
                            "ambiguous_owner",
                            first_name_matches
                                .iter()
                                .take(5)
                                .map(|person| person.full_name.clone())
                                .collect(),
                        ));
                    } else {
                        warnings.push(ProposalWarning::code("unknown_owner"));
                    }
                    (None, Some(name.to_owned()))
                }
            }
        }
    }
}

fn fuzzy_name_matches(needle: &str, candidate: &str) -> bool {
    let needle_words: Vec<&str> = needle.split_whitespace().collect();
    let candidate_words: Vec<&str> = candidate.split_whitespace().collect();
    if needle_words.is_empty() || candidate_words.is_empty() {
        return false;
    }

    if needle_words.len() >= 2 && candidate_words.len() >= 2 {
        let first_ok = close_token(needle_words[0], candidate_words[0], 1);
        let last_ok = close_token(
            needle_words[needle_words.len() - 1],
            candidate_words[candidate_words.len() - 1],
            2,
        );
        return first_ok && last_ok;
    }

    if needle_words.len() == 1 && needle_words[0].chars().count() >= 4 {
        return candidate_words.iter().any(|word| close_token(needle_words[0], word, 1));
    }

    false
}

fn close_token(a: &str, b: &str, max_dist: usize) -> bool {
    if a == b {
        return true;
    }
    let min_len = a.chars().count().min(b.chars().count());
    let allowed = if min_len <= 3 {
        0
    } else if min_len == 4 {
        max_dist.min(1)
    } else {
        max_dist
    };
    allowed > 0 && edit_distance(a, b) <= allowed
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    if a_chars.len().abs_diff(b_chars.len()) > 2 {
        return usize::MAX;
    }

    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr = vec![0; b_chars.len() + 1];

    for (i, &ac) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in b_chars.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    prev[b_chars.len()]
}

pub fn clean_quote(quote: &str) -> Option<String> {
    let trimmed = quote.trim();
    (!trimmed.is_empty()).then(|| trimmed.chars().take(400).collect())
}

fn has_blocking_warning(warnings: &[ProposalWarning]) -> bool {
    warnings.iter().any(|warning| {
        matches!(
            warning.code.as_str(),
            "ambiguous_owner"
                | "unknown_owner"
                | "ambiguous_committee"
                | "unknown_committee"
                | "ambiguous_kpi"
                | "unknown_kpi"
                | "duplicate_kpi_reading"
                | "ambiguous_comment_target"
                | "unknown_comment_target"
                | "unclear_date"
                | "possible_duplicate"
                | "tentative_proposal"
                | "tag_cap_reached"
        )
    })
}

fn committed_from_approved(proposal: &AiProposal) -> CommittedItem {
    CommittedItem {
        proposal_id: proposal.id,
        kind: proposal.kind,
        entity_type: proposal.result_entity_type.clone().unwrap_or_default(),
        entity_id: proposal.result_entity_id.unwrap_or(proposal.source_id),
    }
}

/// Validates same-run dependencies (no missing refs, no cross-run refs, no cycles, no silent
/// parent publishing) and returns a deterministic topological execution order (`AI-B08`).
fn order_with_dependencies(
    pending_ids: &[Uuid],
    selected: &BTreeMap<Uuid, AiProposal>,
    run_proposals: &HashMap<Uuid, AiProposal>,
    unlink_orphaned_children: bool,
) -> laravel::Result<Vec<Uuid>> {
    let pending_set: BTreeSet<Uuid> = pending_ids.iter().copied().collect();

    // Validate every dependency chain for missing/cross-run references and cycles.
    for &id in pending_ids {
        let mut cursor = Some(id);
        let mut seen = HashSet::new();
        while let Some(current_id) = cursor {
            if !seen.insert(current_id) {
                invalid!(dependencies => "dependency_cycle");
            }
            let Some(current) = run_proposals.get(&current_id) else {
                invalid!(dependencies => "invalid_dependency");
            };
            if let Some(dep_id) = current.depends_on_id {
                if !run_proposals.contains_key(&dep_id) {
                    invalid!(dependencies => "invalid_dependency");
                }
                cursor = Some(dep_id);
            } else {
                cursor = None;
            }
        }

        // Check immediate parent eligibility.
        if let Some(parent_id) = selected[&id].depends_on_id {
            let parent = &run_proposals[&parent_id];
            let parent_ready = parent.status == ProposalStatus::Approved && parent.result_entity_id.is_some();
            let parent_in_batch = pending_set.contains(&parent_id);

            if !parent_ready && !parent_in_batch {
                if !unlink_orphaned_children {
                    invalid!(dependencies => "parent_unselected");
                }
                if !matches!(
                    selected[&id].kind,
                    ProposalKind::CreateTask | ProposalKind::CreateCommitteeDecision
                ) {
                    invalid!(dependencies => "parent_required");
                }
            }
        }
    }

    // Kahn's topological sort using a BTreeSet for deterministic execution order.
    let mut in_degree: HashMap<Uuid, usize> = pending_ids.iter().map(|&id| (id, 0)).collect();
    let mut dependents: HashMap<Uuid, Vec<Uuid>> = HashMap::new();

    for &id in pending_ids {
        if let Some(parent_id) = selected[&id].depends_on_id
            && pending_set.contains(&parent_id)
        {
            *in_degree.entry(id).or_default() += 1;
            dependents.entry(parent_id).or_default().push(id);
        }
    }

    let mut ready: BTreeSet<Uuid> = in_degree
        .iter()
        .filter_map(|(&id, &deg)| (deg == 0).then_some(id))
        .collect();
    let mut order = Vec::with_capacity(pending_ids.len());

    while let Some(id) = ready.pop_first() {
        order.push(id);
        if let Some(children) = dependents.get(&id) {
            for &child_id in children {
                let deg = in_degree.get_mut(&child_id).expect("child tracked");
                *deg -= 1;
                if *deg == 0 {
                    ready.insert(child_id);
                }
            }
        }
    }

    if order.len() != pending_ids.len() {
        invalid!(dependencies => "dependency_cycle");
    }

    Ok(order)
}

fn resolve_parent_entity(
    proposal: &AiProposal,
    committed: &HashMap<Uuid, CommittedItem>,
    run_proposals: &HashMap<Uuid, AiProposal>,
) -> Option<(String, Uuid)> {
    let parent_id = proposal.depends_on_id?;
    if let Some(item) = committed.get(&parent_id) {
        return Some((item.entity_type.clone(), item.entity_id));
    }
    let parent = run_proposals.get(&parent_id)?;
    if parent.status == ProposalStatus::Approved {
        Some((parent.result_entity_type.clone()?, parent.result_entity_id?))
    } else {
        None
    }
}

async fn execute_proposal(
    user: &User,
    proposal: &AiProposal,
    override_item: &CommitItem,
    resolved_parent: Option<(String, Uuid)>,
    unlink_orphaned_children: bool,
) -> laravel::Result<(&'static str, Uuid, Value)> {
    let raw_payload = override_item
        .payload
        .clone()
        .unwrap_or_else(|| proposal.payload.0.clone());

    match proposal.kind {
        ProposalKind::CreateTask => {
            user.authorize(TaskPolicy::create, ()).await?;

            let mut payload: TaskProposalPayload = match serde_json::from_value(raw_payload) {
                Ok(parsed) => parsed,
                Err(_) => invalid!(payload => "invalid"),
            };

            if proposal.depends_on_id.is_some() {
                if let Some((ref parent_type, parent_id)) = resolved_parent
                    && parent_type == "note"
                {
                    payload.source_note_id = Some(parent_id);
                } else if unlink_orphaned_children {
                    payload.source_note_id = None;
                }
            }

            let title = payload.title.trim().to_owned();
            if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
                invalid!(title => "required");
            }
            payload.title = title.clone();

            let description = payload
                .description
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            if description
                .as_ref()
                .is_some_and(|value| value.chars().count() > MAX_BODY_CHARS)
            {
                invalid!(description => "max_length");
            }
            payload.description = description.clone();

            let due_date = match payload
                .due_date
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                Some(raw) => match raw.parse::<Date>() {
                    Ok(date) => Some(date),
                    Err(_) => invalid!(due_date => "invalid"),
                },
                None => None,
            };

            if let Some(owner_id) = payload.owner_id {
                let assignable = Person::query()
                    .filter(Person::id.eq(owner_id) & Person::assignable())
                    .exists()
                    .await?;
                if !assignable {
                    invalid!(owner_id => "invalid");
                }
            }

            let viewer = user.viewer_scope().await?;
            if let Some(note_id) = payload.source_note_id {
                let Some(note) = Note::query()
                    .filter(Note::id.eq(note_id) & Note::live())
                    .filter(Note::visible_to(viewer))
                    .first()
                    .await?
                else {
                    return Err(laravel::abort(404));
                };
                user.authorize(NotePolicy::update, &note).await?;
            }

            if let Some(committee_id) = payload.committee_id {
                let active = Committee::query()
                    .filter(Committee::id.eq(committee_id) & Committee::active())
                    .filter(Committee::visible_to(viewer))
                    .exists()
                    .await?;
                if !active {
                    invalid!(committee_id => "invalid");
                }
            }

            let Some(task) = tasks::create(
                user,
                NewTask {
                    title,
                    description,
                    status: TaskStatus::default(),
                    priority: payload.priority,
                    due_date,
                    parent_id: None,
                    owner_id: payload.owner_id,
                    committee_id: payload.committee_id,
                    source_note_id: payload.source_note_id,
                },
            )
            .await?
            else {
                invalid!(task => "refused");
            };

            Ok(("task", task.id, serde_json::to_value(payload)?))
        }
        ProposalKind::CreateCommitteeDecision => {
            let mut payload: DecisionProposalPayload = match serde_json::from_value(raw_payload) {
                Ok(parsed) => parsed,
                Err(_) => invalid!(payload => "invalid"),
            };

            let viewer = user.viewer_scope().await?;
            let Some(committee) = Committee::query()
                .filter(Committee::id.eq(payload.committee_id) & Committee::live())
                .filter(Committee::visible_to(viewer))
                .first()
                .await?
            else {
                return Err(laravel::abort(404));
            };
            user.authorize(CommitteePolicy::update, &committee).await?;

            if proposal.depends_on_id.is_some() {
                if let Some((ref parent_type, parent_id)) = resolved_parent
                    && parent_type == "note"
                {
                    payload.source_note_id = Some(parent_id);
                } else if unlink_orphaned_children {
                    payload.source_note_id = None;
                }
            }

            if let Some(note_id) = payload.source_note_id {
                let Some(note) = Note::query()
                    .filter(Note::id.eq(note_id) & Note::live())
                    .filter(Note::visible_to(viewer))
                    .first()
                    .await?
                else {
                    return Err(laravel::abort(404));
                };
                user.authorize(NotePolicy::update, &note).await?;
                // Decisions can only link to notes belonging to the same committee; unlink cleanly if mismatched.
                if note.committee_id != Some(committee.id) {
                    payload.source_note_id = None;
                }
            }

            let title = payload.title.trim().to_owned();
            if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
                invalid!(title => "required");
            }
            payload.title = title.clone();

            let rationale = payload
                .rationale
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            if rationale
                .as_ref()
                .is_some_and(|value| value.chars().count() > MAX_BODY_CHARS)
            {
                invalid!(rationale => "max_length");
            }
            payload.rationale = rationale.clone();

            let decision_date = match payload
                .decision_date
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                Some(raw) => match raw.parse::<Date>() {
                    Ok(date) => Some(date),
                    Err(_) => invalid!(decision_date => "invalid"),
                },
                None => None,
            };

            let decision = match committees::create_decision(
                user,
                &committee,
                NewCommitteeDecision {
                    reference_code: None,
                    title,
                    rationale,
                    decision_date,
                    status: DecisionStatus::default(),
                    source_note_id: payload.source_note_id,
                },
            )
            .await?
            {
                Ok(decision) => decision,
                Err(DecisionWrite::DuplicateCode) => invalid!(reference_code => "duplicate"),
                Err(DecisionWrite::CommitteeDeleted) => invalid!(committee_id => "deleted"),
                Err(DecisionWrite::InvalidSourceNote) => invalid!(source_note_id => "invalid"),
                Err(DecisionWrite::Stale | DecisionWrite::Done) => invalid!(decision => "conflict"),
            };

            Ok(("committee_decision", decision.id, serde_json::to_value(payload)?))
        }
        ProposalKind::NoteTags => {
            let mut payload: NoteTagsProposalPayload = match serde_json::from_value(raw_payload) {
                Ok(parsed) => parsed,
                Err(_) => invalid!(payload => "invalid"),
            };

            let target_note_id = if proposal.source_type == AiProposal::SOURCE_NOTE {
                if payload.note_id != proposal.source_id {
                    invalid!(note_id => "invalid");
                }
                proposal.source_id
            } else {
                payload.note_id
            };
            payload.note_id = target_note_id;

            let selected_tags: Vec<&TagSuggestion> = payload.tags.iter().filter(|tag| tag.selected).collect();
            if selected_tags.is_empty() {
                invalid!(tags => "required");
            }

            let viewer = user.viewer_scope().await?;
            let Some(note) = Note::query()
                .filter(Note::id.eq(target_note_id) & Note::live())
                .filter(Note::visible_to(viewer))
                .first()
                .await?
            else {
                return Err(laravel::abort(404));
            };
            user.authorize(NotePolicy::update, &note).await?;

            let expected_revision = if proposal.source_type == AiProposal::SOURCE_NOTE {
                let Some(revision) = override_item.source_revision.or(proposal.source_revision) else {
                    invalid!(revision => "required");
                };
                if note.revision != revision {
                    invalid!(revision => "conflict");
                }
                revision
            } else {
                note.revision
            };

            let mut merged = note.tags.0.clone();
            let mut seen: HashSet<String> = merged.iter().map(|tag| tag.to_lowercase()).collect();
            for tag in selected_tags {
                let trimmed = tag.name.trim();
                if trimmed.is_empty() || trimmed.chars().count() > MAX_TAG_CHARS {
                    invalid!(tags => "invalid");
                }
                if seen.insert(trimmed.to_lowercase()) {
                    merged.push(trimmed.to_owned());
                }
            }

            if merged.len() > NOTE_TAG_LIMIT && merged.len() > note.tags.0.len() {
                invalid!(tags => "rule_violation");
            }

            notes::change(
                user,
                &note,
                EditNote {
                    revision: expected_revision,
                    title: Sometimes::Missing,
                    content: Sometimes::Missing,
                    note_type: Sometimes::Missing,
                    note_date: Sometimes::Missing,
                    committee_id: Sometimes::Missing,
                    tags: Sometimes::Present(merged),
                },
            )
            .await?;

            Ok(("note", note.id, serde_json::to_value(payload)?))
        }
        ProposalKind::CreateNote => {
            user.authorize(NotePolicy::create, ()).await?;

            let mut payload: CreateNoteProposalPayload = match serde_json::from_value(raw_payload) {
                Ok(parsed) => parsed,
                Err(_) => invalid!(payload => "invalid"),
            };

            let title = payload.title.trim().to_owned();
            if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
                invalid!(title => "required");
            }
            payload.title = title.clone();

            let content = payload
                .content
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            if content
                .as_ref()
                .is_some_and(|value| value.chars().count() > MAX_BODY_CHARS)
            {
                invalid!(content => "max_length");
            }
            payload.content = content.clone();

            let note_date = match payload
                .note_date
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                Some(raw) => match raw.parse::<Date>() {
                    Ok(date) => Some(date),
                    Err(_) => invalid!(note_date => "invalid"),
                },
                None => None,
            };

            let mut clean_tags = Vec::new();
            let mut seen_tags = HashSet::new();
            for raw_tag in &payload.tags {
                let trimmed = raw_tag.trim();
                if trimmed.is_empty() || trimmed.chars().count() > MAX_TAG_CHARS {
                    continue;
                }
                if seen_tags.insert(trimmed.to_lowercase()) {
                    clean_tags.push(trimmed.to_owned());
                }
                if clean_tags.len() >= NOTE_TAG_LIMIT {
                    break;
                }
            }
            payload.tags = clean_tags.clone();

            let viewer = user.viewer_scope().await?;
            if let Some(committee_id) = payload.committee_id {
                let active = Committee::query()
                    .filter(Committee::id.eq(committee_id) & Committee::active())
                    .filter(Committee::visible_to(viewer))
                    .exists()
                    .await?;
                if !active {
                    invalid!(committee_id => "invalid");
                }
            }

            let note = notes::add(
                user,
                NewNote {
                    title,
                    content,
                    note_type: None,
                    note_date,
                    committee_id: payload.committee_id,
                },
            )
            .await?;

            if !clean_tags.is_empty() {
                notes::change(
                    user,
                    &note,
                    EditNote {
                        revision: note.revision,
                        title: Sometimes::Missing,
                        content: Sometimes::Missing,
                        note_type: Sometimes::Missing,
                        note_date: Sometimes::Missing,
                        committee_id: Sometimes::Missing,
                        tags: Sometimes::Present(clean_tags),
                    },
                )
                .await?;
            }

            Ok(("note", note.id, serde_json::to_value(payload)?))
        }
        ProposalKind::CreateKpiReading => {
            let mut payload: KpiReadingProposalPayload = match serde_json::from_value(raw_payload) {
                Ok(parsed) => parsed,
                Err(_) => invalid!(payload => "invalid"),
            };

            let Some(kpi_id) = payload.kpi_id else {
                invalid!(kpi_id => "required");
            };

            let viewer = user.viewer_scope().await?;
            let Some(kpi) = Kpi::query()
                .filter(Kpi::id.eq(kpi_id) & Kpi::live())
                .filter(Kpi::visible_to(viewer))
                .first()
                .await?
            else {
                return Err(laravel::abort(404));
            };
            user.authorize(KpiPolicy::record_reading, &kpi).await?;

            let reading_date = match payload
                .reading_date
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                Some(raw) => match raw.parse::<Date>() {
                    Ok(date) => date,
                    Err(_) => invalid!(reading_date => "invalid"),
                },
                None => invalid!(reading_date => "required"),
            };

            let normalized_value = normalize_numerals(&payload.value);
            let Ok(value) = normalized_value.parse::<Decimal>() else {
                invalid!(value => "invalid");
            };
            let min = Decimal::from(-MAX_READING_ABS);
            let max = Decimal::from(MAX_READING_ABS);
            if value < min || value > max {
                invalid!(value => "invalid");
            }
            payload.value = value.to_string();
            payload.kpi_name = Some(kpi.name.clone());
            payload.kpi_unit = Some(kpi.unit);

            let note = payload
                .note
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            if note
                .as_ref()
                .is_some_and(|value| value.chars().count() > MAX_READING_NOTE_CHARS)
            {
                invalid!(note => "max_length");
            }
            payload.note = note.clone();

            kpis::record_reading(
                user,
                &kpi,
                NewReading {
                    reading_date,
                    value,
                    note,
                    overwrite: payload.overwrite,
                },
            )
            .await?;

            Ok(("kpi", kpi.id, serde_json::to_value(payload)?))
        }
        ProposalKind::CreateComment => {
            let mut payload: CommentProposalPayload = match serde_json::from_value(raw_payload) {
                Ok(parsed) => parsed,
                Err(_) => invalid!(payload => "invalid"),
            };

            let entity_type: &'static str = match payload.entity_type.trim() {
                "task" => "task",
                "person" => "person",
                "kpi" => "kpi",
                _ => invalid!(entity_type => "invalid"),
            };
            payload.entity_type = entity_type.to_owned();

            let Some(entity_id) = payload.entity_id else {
                invalid!(entity_id => "required");
            };

            let body = payload.body.trim().to_owned();
            if body.is_empty() {
                invalid!(body => "required");
            }
            if body.chars().count() > MAX_COMMENT_CHARS {
                invalid!(body => "max_length");
            }
            payload.body = body.clone();

            comments::add(
                user,
                NewComment {
                    entity_type: entity_type.to_owned(),
                    entity_id,
                    body,
                },
            )
            .await?;

            Ok((entity_type, entity_id, serde_json::to_value(payload)?))
        }
    }
}

async fn reconcile_note_checkboxes(
    user: &User,
    note_id: Uuid,
    promoted_titles: &[String],
) -> laravel::Result<Option<i64>> {
    let Some(note) = Note::query()
        .filter(Note::id.eq(note_id) & Note::live())
        .first()
        .await?
    else {
        return Ok(None);
    };
    let Some(existing) = note.content.as_deref() else {
        return Ok(None);
    };
    let Some(rewritten) = reconcile_promoted_checkboxes(existing, promoted_titles) else {
        return Ok(None);
    };

    let revision = notes::change(
        user,
        &note,
        EditNote {
            revision: note.revision,
            title: Sometimes::Missing,
            content: Sometimes::Present(Some(rewritten)),
            note_type: Sometimes::Missing,
            note_date: Sometimes::Missing,
            committee_id: Sometimes::Missing,
            tags: Sometimes::Missing,
        },
    )
    .await?;

    Ok(Some(revision))
}
