use std::collections::HashMap;
use std::pin::Pin;

use laravel::db::{self, Json as DbJson};
use laravel::model::{create, update};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::validation::Sometimes;
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::assistant::resolve_live_titles;
use crate::actions::audit;
use crate::actions::comments::{self, NewComment};
use crate::actions::committees;
use crate::actions::kpis::{self, EditKpi, NewReading, TargetChange, TargetsWrite};
use crate::actions::notes::{self, EditNote, NewNote};
use crate::actions::tasks::{self, Completion, EditTask, NewTask, Write};
use crate::ai::tools::assistant::DraftProposal;
use crate::models::{
    AssistantCitationRef, AssistantProposal, AssistantProposalKind, AssistantProposalPolicy, AssistantProposalStatus,
    AssistantProposalWarning, AssistantThread, AssistantThreadPolicy, AssistantTurn, Comment, Committee, Kpi,
    KpiPolicy, KpiReading, KpiTarget, Note, NotePolicy, NoteType, Person, ProposalDuplicateRef, Task, TaskPolicy,
    TaskPriority, TaskStatus, User,
};

/// Serialized Action Proposal Card sent to the frontend (`ASST-W02`..`ASST-W07`).
#[derive(Debug, Clone, Serialize)]
pub struct AssistantProposalView {
    pub id: Uuid,
    pub turn_id: Uuid,
    pub thread_id: Uuid,
    pub kind: AssistantProposalKind,
    pub status: AssistantProposalStatus,
    pub position: i32,
    pub target: Option<AssistantCitationRef>,
    pub result: Option<AssistantCitationRef>,
    pub before_snapshot: Value,
    pub payload: Value,
    pub warnings: Vec<AssistantProposalWarning>,
    pub has_blocking_warning: bool,
    pub error_code: Option<String>,
    pub applied_at: Option<Timestamp>,
    pub undone_at: Option<Timestamp>,
    pub discarded_at: Option<Timestamp>,
}

/// Typed failure returned when applying, discarding, or undoing an Assistant proposal.
#[derive(Debug)]
pub enum ProposalActionError {
    AlreadySettled,
    PermissionDenied(Box<AssistantProposalView>),
    ValidationFailed {
        field: String,
        proposal: Box<AssistantProposalView>,
    },
    Stale(Box<AssistantProposalView>),
    NotFound(Box<AssistantProposalView>),
    UndoConflict {
        target: Option<AssistantCitationRef>,
    },
}

/// The card after an action, or why it was refused. A refusal is saved; an error saves nothing.
pub type Outcome = laravel::Result<Result<AssistantProposalView, ProposalActionError>>;

fn has_blocking(warnings: &[AssistantProposalWarning]) -> bool {
    warnings.iter().any(|w| w.blocking)
}

fn parse_uuid(value: Option<&Value>) -> Option<Uuid> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| Uuid::parse_str(s).ok())
}

fn parse_date(value: Option<&Value>) -> Option<Date> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<Date>().ok())
}

fn parse_priority(value: Option<&Value>) -> Option<TaskPriority> {
    match value
        .and_then(Value::as_str)
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("low") => Some(TaskPriority::Low),
        Some("medium") => Some(TaskPriority::Medium),
        Some("high") => Some(TaskPriority::High),
        Some("urgent") => Some(TaskPriority::Urgent),
        _ => None,
    }
}

fn parse_open_status(value: Option<&Value>) -> Option<TaskStatus> {
    match value
        .and_then(Value::as_str)
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("inbox") => Some(TaskStatus::Inbox),
        Some("next_action") => Some(TaskStatus::NextAction),
        Some("waiting_on") => Some(TaskStatus::WaitingOn),
        Some("someday") => Some(TaskStatus::Someday),
        _ => None,
    }
}

fn parse_note_type(value: Option<&Value>) -> Option<NoteType> {
    match value
        .and_then(Value::as_str)
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("board_meeting") => Some(NoteType::BoardMeeting),
        Some("executive_meeting") => Some(NoteType::ExecutiveMeeting),
        Some("sector_meeting") => Some(NoteType::SectorMeeting),
        Some("one_on_one") => Some(NoteType::OneOnOne),
        Some("personal") => Some(NoteType::Personal),
        Some("other") => Some(NoteType::Other),
        _ => None,
    }
}

fn priority_str(priority: Option<TaskPriority>) -> Option<&'static str> {
    match priority {
        Some(TaskPriority::Low) => Some("low"),
        Some(TaskPriority::Medium) => Some("medium"),
        Some(TaskPriority::High) => Some("high"),
        Some(TaskPriority::Urgent) => Some("urgent"),
        None => None,
    }
}

fn person_display(person: &Person) -> String {
    person
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&person.full_name)
        .to_owned()
}

/// ASST-W05: write an audit log entry for every proposal lifecycle outcome (applied, undone, discarded, failed).
async fn audit_proposal(
    user: &User,
    proposal: &AssistantProposal,
    outcome: &'static str,
    error_code: Option<&str>,
) -> laravel::Result<()> {
    let action = format!("assistant_proposal.{outcome}");
    let subject = proposal
        .result_entity_id
        .or(proposal.target_entity_id)
        .unwrap_or(proposal.id);

    let details = json!({
        "proposal_id": proposal.id,
        "thread_id": proposal.thread_id,
        "turn_id": proposal.turn_id,
        "kind": proposal.kind.as_str(),
        "target_entity_type": proposal.target_entity_type,
        "target_entity_id": proposal.target_entity_id,
        "result_entity_type": proposal.result_entity_type,
        "result_entity_id": proposal.result_entity_id,
        "outcome": outcome,
        "error_code": error_code,
    });

    audit::record_change(Some(user), &action, subject, details).await
}

/// Persist all staged [`DraftProposal`] items collected during a completed Assistant turn (`ASST-W01`).
pub async fn persist_draft_proposals(
    user: &User,
    thread_id: Uuid,
    turn_id: Uuid,
    drafts: Vec<DraftProposal>,
) -> laravel::Result<Vec<AssistantProposalView>> {
    if drafts.is_empty() {
        return Ok(Vec::new());
    }

    let mut saved = Vec::with_capacity(drafts.len());
    for (idx, mut draft) in drafts.into_iter().enumerate() {
        draft.warnings.extend(overlong(draft.kind, &draft.payload));
        let position = i32::try_from(idx).unwrap_or(i32::MAX);
        let proposal = create!(AssistantProposal {
            user_id: user.id,
            thread_id: thread_id,
            turn_id: turn_id,
            kind: draft.kind,
            status: AssistantProposalStatus::Pending,
            position: position,
            target_entity_type: draft.target_entity_type,
            target_entity_id: draft.target_entity_id,
            expected_revision: draft.expected_revision,
            before_snapshot: DbJson(draft.before_snapshot),
            payload: DbJson(draft.payload),
            warnings: DbJson(draft.warnings),
            undo_data: DbJson(json!({})),
        })
        .await?;
        saved.push(proposal);
    }

    hydrate_proposals(user, saved).await
}

/// Load and live-hydrate all proposals belonging to `turn_ids`, grouped by `turn_id`.
pub async fn load_proposals_by_turn(
    user: &User,
    turn_ids: &[Uuid],
) -> laravel::Result<HashMap<Uuid, Vec<AssistantProposalView>>> {
    if turn_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let rows = AssistantProposal::query()
        .filter(AssistantProposal::owned_by(user.id) & AssistantProposal::turn_id.is_in(turn_ids.to_vec()))
        .order_by(AssistantProposal::position.asc())
        .order_by(AssistantProposal::created_at.asc())
        .get()
        .await?;

    let hydrated = hydrate_proposals(user, rows).await?;
    let mut grouped: HashMap<Uuid, Vec<AssistantProposalView>> = HashMap::new();
    for view in hydrated {
        grouped.entry(view.turn_id).or_default().push(view);
    }
    Ok(grouped)
}

/// Live-hydrate target/result record chips and duplicate warning titles for `user` (`ASST-B02`, `ASST-W03`).
pub async fn hydrate_proposals(
    user: &User,
    proposals: Vec<AssistantProposal>,
) -> laravel::Result<Vec<AssistantProposalView>> {
    if proposals.is_empty() {
        return Ok(Vec::new());
    }

    let viewer = user.viewer_scope().await?;
    let mut refs = Vec::new();
    for p in &proposals {
        if let (Some(kind), Some(id)) = (p.target_entity_type.as_deref(), p.target_entity_id) {
            refs.push(AssistantCitationRef::stored(kind, id, None));
        }
        if let (Some(kind), Some(id)) = (p.result_entity_type.as_deref(), p.result_entity_id) {
            refs.push(AssistantCitationRef::stored(kind, id, None));
        }
        for warning in &p.warnings.0 {
            for dup in &warning.duplicates {
                refs.push(AssistantCitationRef::stored(&dup.entity_type, dup.id, None));
            }
        }
    }

    let titles = resolve_live_titles(viewer, &refs).await?;
    let resolve_ref = |kind: Option<&str>, id: Option<Uuid>| -> Option<AssistantCitationRef> {
        let kind = kind?;
        let id = id?;
        let (title, committee_id) = titles.get(&(kind.to_owned(), id))?;
        Some(AssistantCitationRef {
            entity_type: kind.to_owned(),
            id,
            committee_id: *committee_id,
            title: title.clone(),
        })
    };

    Ok(proposals
        .into_iter()
        .map(|p| {
            let target = resolve_ref(p.target_entity_type.as_deref(), p.target_entity_id);
            let result = resolve_ref(p.result_entity_type.as_deref(), p.result_entity_id);
            let warnings: Vec<AssistantProposalWarning> = p
                .warnings
                .0
                .into_iter()
                .map(|mut w| {
                    if !w.duplicates.is_empty() {
                        w.duplicates = w
                            .duplicates
                            .into_iter()
                            .filter_map(|dup| {
                                let (title, _) = titles.get(&(dup.entity_type.clone(), dup.id))?;
                                Some(ProposalDuplicateRef {
                                    entity_type: dup.entity_type,
                                    id: dup.id,
                                    title: title.clone(),
                                })
                            })
                            .collect();
                    }
                    w
                })
                .filter(|w| w.code != "possible_duplicate" || !w.duplicates.is_empty())
                .collect();

            let has_blocking_warning = has_blocking(&warnings);
            AssistantProposalView {
                id: p.id,
                turn_id: p.turn_id,
                thread_id: p.thread_id,
                kind: p.kind,
                status: p.status,
                position: p.position,
                target,
                result,
                before_snapshot: p.before_snapshot.0,
                payload: p.payload.0,
                warnings,
                has_blocking_warning,
                error_code: p.error_code,
                applied_at: p.applied_at,
                undone_at: p.undone_at,
                discarded_at: p.discarded_at,
            }
        })
        .collect())
}

async fn hydrate_one(user: &User, proposal: AssistantProposal) -> laravel::Result<AssistantProposalView> {
    let mut list = hydrate_proposals(user, vec![proposal]).await?;
    Ok(list.pop().expect("hydrated single proposal"))
}

/// The rows a card may still change: each keeps everything the server staged but `field`, and one left out is dropped.
/// Rows are matched by their key, so an edit can never name another period or person.
fn merge_rows(current: Option<&Value>, edited: Option<&Value>, field: &str) -> Vec<Value> {
    let staged = current.and_then(Value::as_array).cloned().unwrap_or_default();
    let Some(edited) = edited.and_then(Value::as_array) else {
        return staged;
    };

    staged
        .into_iter()
        .filter_map(|mut row| {
            let edit = edited.iter().find(|edit| edit.get("key") == row.get("key"))?;
            let text = edit.get(field).and_then(Value::as_str).unwrap_or("").trim();
            row[field] = json!(text);
            Some(row)
        })
        .collect()
}

fn missing(field: &str) -> AssistantProposalWarning {
    AssistantProposalWarning {
        code: "missing_required".to_owned(),
        blocking: true,
        field: Some(field.to_owned()),
        resolved_value: None,
        source_text: None,
        candidates: Vec::new(),
        duplicates: Vec::new(),
    }
}

/// The longest text each field may hold, as the record's own form allows it.
fn text_limits(kind: AssistantProposalKind) -> &'static [(&'static str, usize)] {
    match kind {
        AssistantProposalKind::CreateTask
        | AssistantProposalKind::UpdateTask
        | AssistantProposalKind::CreateSubtask => &[("title", 500), ("description", 50_000)],
        AssistantProposalKind::DraftNote | AssistantProposalKind::UpdateNote => &[("title", 500), ("content", 50_000)],
        AssistantProposalKind::AddKpiReading => &[("note", 2000)],
        AssistantProposalKind::AddComment => &[("body", 1000)],
        AssistantProposalKind::CompleteTask
        | AssistantProposalKind::ReopenTask
        | AssistantProposalKind::UpdateKpiOwner
        | AssistantProposalKind::SetKpiTargets => &[],
    }
}

/// ASST-W03: one blocking warning, carrying the limit, for every text that is longer than its record can hold.
fn overlong(kind: AssistantProposalKind, payload: &Value) -> Vec<AssistantProposalWarning> {
    text_limits(kind)
        .iter()
        .filter(|(field, limit)| {
            payload[*field]
                .as_str()
                .is_some_and(|text| text.trim().chars().count() > *limit)
        })
        .map(|(field, limit)| AssistantProposalWarning {
            code: "too_long".to_owned(),
            resolved_value: Some(limit.to_string()),
            ..missing(field)
        })
        .collect()
}

/// Merge whitelisted user edits from inline "Edit details" into a proposal's payload and re-evaluate warnings.
async fn merge_edits(
    kind: AssistantProposalKind,
    current_payload: &Value,
    edits: Option<&Value>,
    current_warnings: &[AssistantProposalWarning],
) -> laravel::Result<(Value, Vec<AssistantProposalWarning>)> {
    let mut map = current_payload.as_object().cloned().unwrap_or_default();

    if let Some(edit_map) = edits.and_then(Value::as_object) {
        let allowed: &[&str] = match kind {
            AssistantProposalKind::CreateTask => &[
                "title",
                "description",
                "owner_id",
                "due_date",
                "priority",
                "committee_id",
            ],
            AssistantProposalKind::UpdateTask => &[
                "title",
                "description",
                "owner_id",
                "due_date",
                "priority",
                "status",
                "committee_id",
            ],
            AssistantProposalKind::CompleteTask | AssistantProposalKind::ReopenTask => &[],
            AssistantProposalKind::DraftNote => &["title", "content", "note_type", "note_date", "committee_id"],
            AssistantProposalKind::UpdateNote => &["title", "content"],
            AssistantProposalKind::AddKpiReading => &["value", "reading_date", "note"],
            AssistantProposalKind::AddComment => &["body"],
            AssistantProposalKind::CreateSubtask => &["title", "description", "owner_id", "due_date", "priority"],
            AssistantProposalKind::UpdateKpiOwner => &["owner_id"],
            AssistantProposalKind::SetKpiTargets => &[],
        };

        for key in allowed {
            if let Some(val) = edit_map.get(*key) {
                map.insert((*key).to_owned(), val.clone());
                // The name goes with the person; one who was picked is named again below.
                if *key == "owner_id" {
                    map.insert("owner_name".to_owned(), Value::Null);
                }
            }
        }

        let rows = match kind {
            AssistantProposalKind::CreateTask => Some(("subtasks", "title")),
            AssistantProposalKind::SetKpiTargets => Some(("targets", "target_value")),
            _ => None,
        };
        if let Some((list, field)) = rows
            && edit_map.contains_key(list)
        {
            let merged = merge_rows(map.get(list), edit_map.get(list), field);
            map.insert(list.to_owned(), Value::Array(merged));
        }
    }

    // Re-resolve owner_name if owner_id was edited/picked.
    if matches!(
        kind,
        AssistantProposalKind::CreateTask
            | AssistantProposalKind::UpdateTask
            | AssistantProposalKind::CreateSubtask
            | AssistantProposalKind::UpdateKpiOwner
    ) && let Some(owner_id) = parse_uuid(map.get("owner_id"))
        && let Some(person) = Person::query()
            .filter(Person::id.eq(owner_id) & Person::assignable())
            .first()
            .await?
    {
        map.insert("owner_name".to_owned(), json!(person_display(&person)));
    }

    // Re-compute blocking warnings after edits.
    let mut next_warnings: Vec<AssistantProposalWarning> =
        current_warnings.iter().filter(|w| !w.blocking).cloned().collect();

    // Preserve ambiguous_owner if still unresolved.
    if let Some(ambig) = current_warnings.iter().find(|w| w.code == "ambiguous_owner")
        && parse_uuid(map.get("owner_id")).is_none()
    {
        next_warnings.push(ambig.clone());
    }

    // Re-check required fields.
    match kind {
        AssistantProposalKind::CreateTask | AssistantProposalKind::CreateSubtask | AssistantProposalKind::DraftNote => {
            let title = map.get("title").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if title.is_empty() {
                next_warnings.push(missing("title"));
            }
        }
        AssistantProposalKind::UpdateTask => {
            if let Some(raw_title) = map.get("title").and_then(Value::as_str)
                && raw_title.trim().is_empty()
            {
                next_warnings.push(missing("title"));
            }
        }
        AssistantProposalKind::AddKpiReading => {
            let val = map.get("value").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if kpis::target_amount(val).is_none() {
                next_warnings.push(missing("value"));
            }
            if parse_date(map.get("reading_date")).is_none() {
                next_warnings.push(missing("reading_date"));
            }
        }
        AssistantProposalKind::AddComment => {
            let body = map.get("body").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if body.is_empty() {
                next_warnings.push(missing("body"));
            }
        }
        AssistantProposalKind::UpdateKpiOwner => {
            if parse_uuid(map.get("owner_id")).is_none() && !has_blocking(&next_warnings) {
                next_warnings.push(missing("owner_id"));
            }
        }
        AssistantProposalKind::SetKpiTargets => {
            let rows = map.get("targets").and_then(Value::as_array);
            let complete = rows.is_some_and(|rows| {
                !rows.is_empty()
                    && rows
                        .iter()
                        .all(|row| row["target_value"].as_str().and_then(kpis::target_amount).is_some())
            });
            if !complete {
                next_warnings.push(missing("targets"));
            }
        }
        _ => {}
    }

    if let Some(rows) = map.get("subtasks").and_then(Value::as_array)
        && rows.iter().any(|row| {
            let length = row["title"].as_str().map_or(0, |title| title.trim().chars().count());
            length == 0 || length > 500
        })
    {
        next_warnings.push(missing("subtasks"));
    }

    let payload = Value::Object(map);
    next_warnings.extend(overlong(kind, &payload));

    Ok((payload, next_warnings))
}

/// The card as it stands now, held until the transaction ends, or nothing once it has left `status`. Two clicks on
/// one card therefore act one after the other, and the second finds it settled.
async fn hold(
    proposal: &AssistantProposal,
    status: AssistantProposalStatus,
) -> laravel::Result<Option<AssistantProposal>> {
    AssistantProposal::query()
        .filter(AssistantProposal::id.eq(proposal.id) & AssistantProposal::status.eq(status))
        .lock_for_update()
        .first()
        .await
}

/// ASST-W02, ASST-W04, ASST-W05: validate, re-authorize, version-check, and apply one server-stored proposal.
pub async fn apply_proposal(user: &User, proposal: AssistantProposal, edits: Option<Value>) -> Outcome {
    user.authorize(AssistantProposalPolicy::update, &proposal).await?;

    // The record's change and the card's new state are saved together, or not at all.
    db::transaction(async |_| {
        let Some(proposal) = hold(&proposal, AssistantProposalStatus::Pending).await? else {
            return Ok(Err(ProposalActionError::AlreadySettled));
        };

        Box::pin(apply_held(user, proposal, edits)).await
    })
    .await
}

async fn apply_held(user: &User, mut proposal: AssistantProposal, edits: Option<Value>) -> Outcome {
    let (merged_payload, mut next_warnings) =
        merge_edits(proposal.kind, &proposal.payload.0, edits.as_ref(), &proposal.warnings.0).await?;

    // A date changed on the card may land on another reading, which the card has to show before it is replaced.
    let date = parse_date(merged_payload.get("reading_date"));
    let mut replaces_another = false;
    if proposal.kind == AssistantProposalKind::AddKpiReading
        && date != parse_date(proposal.payload.0.get("reading_date"))
        && let Some(date) = date
        && let Some(kpi) = target_kpi(user, &proposal).await?
    {
        let existing = reading_on(&kpi, date).await?;
        let value = existing.as_ref().map(|reading| reading.value.to_string());
        next_warnings.retain(|warning| warning.field.as_deref() != Some("reading_date"));
        if existing.is_some() {
            next_warnings.push(AssistantProposalWarning {
                code: "duplicate_reading_date".to_owned(),
                blocking: false,
                resolved_value: value.clone(),
                source_text: Some(date.to_string()),
                ..missing("reading_date")
            });
        }
        let mut before = proposal.before_snapshot.0.clone();
        before["existing_date_value"] = json!(value);
        replaces_another = existing.is_some();
        update!(proposal {
            before_snapshot: DbJson(before),
            expected_revision: existing.map(|reading| reading.revision),
        })
        .await?;
    }

    // Persist edited payload & re-evaluated warnings even if validation/permission fails so the card reflects them.
    update!(proposal {
        payload: DbJson(merged_payload.clone()),
        warnings: DbJson(next_warnings.clone()),
    })
    .await?;

    if let Some(blocker) = next_warnings.iter().find(|w| w.blocking) {
        let field = blocker.field.clone().unwrap_or_else(|| blocker.code.clone());
        audit_proposal(user, &proposal, "failed", Some(&blocker.code)).await?;
        let view = hydrate_one(user, proposal).await?;
        return Ok(Err(ProposalActionError::ValidationFailed {
            field,
            proposal: Box::new(view),
        }));
    }

    if replaces_another {
        let view = hydrate_one(user, proposal).await?;
        return Ok(Err(ProposalActionError::ValidationFailed {
            field: "reading_date".to_owned(),
            proposal: Box::new(view),
        }));
    }

    write_change(user, proposal, &merged_payload).await
}

/// The card's own write. Boxed for each kind: held in one future, the ten together overflow a thread's stack.
fn write_change<'a>(
    user: &'a User,
    proposal: AssistantProposal,
    payload: &'a Value,
) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>> {
    match proposal.kind {
        AssistantProposalKind::CreateTask | AssistantProposalKind::CreateSubtask => {
            Box::pin(apply_create_task(user, proposal, payload))
        }
        AssistantProposalKind::UpdateTask => Box::pin(apply_update_task(user, proposal, payload)),
        AssistantProposalKind::CompleteTask => Box::pin(apply_complete_task(user, proposal)),
        AssistantProposalKind::ReopenTask => Box::pin(apply_reopen_task(user, proposal)),
        AssistantProposalKind::DraftNote => Box::pin(apply_draft_note(user, proposal, payload)),
        AssistantProposalKind::UpdateNote => Box::pin(apply_update_note(user, proposal, payload)),
        AssistantProposalKind::AddKpiReading => Box::pin(apply_add_kpi_reading(user, proposal, payload)),
        AssistantProposalKind::AddComment => Box::pin(apply_add_comment(user, proposal, payload)),
        AssistantProposalKind::UpdateKpiOwner => Box::pin(apply_update_kpi_owner(user, proposal, payload)),
        AssistantProposalKind::SetKpiTargets => Box::pin(apply_set_kpi_targets(user, proposal, payload)),
    }
}

/// The change is written: the card names the record it touched and keeps what Undo needs.
async fn mark_applied(
    user: &User,
    mut proposal: AssistantProposal,
    entity_type: &str,
    entity_id: Uuid,
    undo: Value,
) -> Outcome {
    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Applied,
        result_entity_type: Some(entity_type.to_owned()),
        result_entity_id: Some(entity_id),
        undo_data: DbJson(undo),
        error_code: None,
        applied_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "applied", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
}

/// The card's task, or nothing when it is gone or this reader may no longer open it.
async fn target_task(user: &User, proposal: &AssistantProposal) -> laravel::Result<Option<Task>> {
    let task = match proposal.target_entity_id {
        Some(id) => Task::find(id).await?,
        None => None,
    };

    Ok(match task {
        Some(task) if task.deleted_at.is_none() && user.can(TaskPolicy::view, &task).await? => Some(task),
        _ => None,
    })
}

/// The card's KPI, or nothing when it is gone or this reader may no longer open it.
async fn target_kpi(user: &User, proposal: &AssistantProposal) -> laravel::Result<Option<Kpi>> {
    let kpi = match proposal.target_entity_id {
        Some(id) => Kpi::find(id).await?,
        None => None,
    };

    Ok(match kpi {
        Some(kpi) if kpi.deleted_at.is_none() && user.can(KpiPolicy::view, &kpi).await? => Some(kpi),
        _ => None,
    })
}

async fn reading_on(kpi: &Kpi, date: Date) -> laravel::Result<Option<KpiReading>> {
    KpiReading::query()
        .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::reading_date.eq(date) & KpiReading::live())
        .first()
        .await
}

async fn mark_failed(
    user: &User,
    mut proposal: AssistantProposal,
    code: &str,
) -> laravel::Result<AssistantProposalView> {
    update!(proposal {
        status: AssistantProposalStatus::Failed,
        error_code: Some(code.to_owned()),
    })
    .await?;
    audit_proposal(user, &proposal, "failed", Some(code)).await?;
    hydrate_one(user, proposal).await
}

async fn fail_permission(user: &User, proposal: AssistantProposal) -> Outcome {
    let view = mark_failed(user, proposal, "permission_denied").await?;
    Ok(Err(ProposalActionError::PermissionDenied(Box::new(view))))
}

/// The record is gone, or this reader may no longer open it.
async fn fail_missing(user: &User, proposal: AssistantProposal) -> Outcome {
    let view = mark_failed(user, proposal, "not_found").await?;
    Ok(Err(ProposalActionError::NotFound(Box::new(view))))
}

async fn fail_validation(user: &User, proposal: AssistantProposal, field: &str) -> Outcome {
    audit_proposal(user, &proposal, "failed", Some("missing_required")).await?;
    let view = hydrate_one(user, proposal).await?;
    Ok(Err(ProposalActionError::ValidationFailed {
        field: field.to_owned(),
        proposal: Box::new(view),
    }))
}

async fn mark_stale(user: &User, mut proposal: AssistantProposal, fresh_snapshot: Value) -> Outcome {
    update!(proposal {
        status: AssistantProposalStatus::Stale,
        before_snapshot: DbJson(fresh_snapshot),
        error_code: Some("stale".to_owned()),
    })
    .await?;
    audit_proposal(user, &proposal, "failed", Some("stale")).await?;
    let view = hydrate_one(user, proposal).await?;
    Ok(Err(ProposalActionError::Stale(Box::new(view))))
}

async fn apply_create_task(user: &User, proposal: AssistantProposal, payload: &Value) -> Outcome {
    if !user.can(TaskPolicy::create, ()).await? {
        return fail_permission(user, proposal).await;
    }

    let parent_id = match proposal.kind {
        AssistantProposalKind::CreateSubtask => {
            let Some(parent) = target_task(user, &proposal).await? else {
                return fail_missing(user, proposal).await;
            };
            if !user.can(TaskPolicy::work, &parent).await? {
                return fail_permission(user, proposal).await;
            }
            // Finished, or moved under another task, since the card was made.
            if parent.status.is_finished() || parent.parent_id.is_some() {
                return mark_stale(user, proposal, json!({})).await;
            }
            Some(parent.id)
        }
        _ => None,
    };

    let title = payload
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    let description = payload
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let owner_id = parse_uuid(payload.get("owner_id"));
    let due_date = parse_date(payload.get("due_date"));
    let priority = parse_priority(payload.get("priority"));
    let committee_id = parse_uuid(payload.get("committee_id"));
    let source_note_id = parse_uuid(payload.get("source_note_id"));

    if let Some(cid) = committee_id
        && committees::authorize_work(user, cid).await.is_err()
    {
        return fail_permission(user, proposal).await;
    }

    let subtasks: Vec<NewTask> = payload
        .get("subtasks")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|row| NewTask {
            title: row["title"].as_str().unwrap_or("").trim().to_owned(),
            description: None,
            status: TaskStatus::Inbox,
            priority: None,
            due_date: parse_date(row.get("due_date")),
            parent_id: None,
            owner_id: parse_uuid(row.get("owner_id")),
            committee_id: None,
            source_note_id: None,
        })
        .collect();

    // A task and the subtasks proposed with it are created together, or not at all.
    let created = db::transaction(async |_| {
        let created = tasks::add(
            user,
            NewTask {
                title,
                description,
                status: TaskStatus::Inbox,
                priority,
                due_date,
                parent_id,
                owner_id,
                committee_id,
                source_note_id,
            },
        )
        .await?;

        for subtask in subtasks {
            tasks::add(
                user,
                NewTask {
                    parent_id: Some(created.id),
                    ..subtask
                },
            )
            .await?;
        }

        Ok(created)
    })
    .await?;

    let undo = json!({
        "created_id": created.id,
        "revision": created.revision,
    });
    mark_applied(user, proposal, "task", created.id, undo).await
}

async fn apply_update_task(user: &User, proposal: AssistantProposal, payload: &Value) -> Outcome {
    let Some(task) = target_task(user, &proposal).await? else {
        return fail_missing(user, proposal).await;
    };
    if !user.can(TaskPolicy::update, &task).await? {
        return fail_permission(user, proposal).await;
    }

    if let Some(expected) = proposal.expected_revision
        && task.revision != expected
    {
        let fresh_owner = match task.owner_id {
            Some(pid) => Person::find(pid).await?.map(|p| person_display(&p)),
            None => None,
        };
        let fresh_committee = match task.committee_id {
            Some(cid) => Committee::find(cid).await?.map(|c| c.name),
            None => None,
        };
        return mark_stale(
            user,
            proposal,
            json!({
                "title": task.title,
                "description": task.description,
                "owner_id": task.owner_id,
                "owner_name": fresh_owner,
                "due_date": task.due_date.map(|d| d.to_string()),
                "priority": priority_str(task.priority),
                "status": task.status,
                "committee_id": task.committee_id,
                "committee_name": fresh_committee,
            }),
        )
        .await;
    }

    let obj = payload.as_object();
    let title = match obj.and_then(|m| m.get("title")).and_then(Value::as_str) {
        Some(t) => Sometimes::Present(t.trim().to_owned()),
        None => Sometimes::Missing,
    };
    let description = match obj.and_then(|m| m.get("description")) {
        Some(Value::Null) => Sometimes::Present(None),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            Sometimes::Present((!trimmed.is_empty()).then(|| trimmed.to_owned()))
        }
        _ => Sometimes::Missing,
    };
    let owner_id = match obj.and_then(|m| m.get("owner_id")) {
        Some(Value::Null) => Sometimes::Present(None),
        Some(v) => Sometimes::Present(parse_uuid(Some(v))),
        None => Sometimes::Missing,
    };
    let due_date = match obj.and_then(|m| m.get("due_date")) {
        Some(Value::Null) => Sometimes::Present(None),
        Some(v) => Sometimes::Present(parse_date(Some(v))),
        None => Sometimes::Missing,
    };
    let priority = match obj.and_then(|m| m.get("priority")) {
        Some(Value::Null) => Sometimes::Present(None),
        Some(v) => Sometimes::Present(parse_priority(Some(v))),
        None => Sometimes::Missing,
    };
    let status = match parse_open_status(obj.and_then(|m| m.get("status"))) {
        Some(s) => Sometimes::Present(s),
        None => Sometimes::Missing,
    };
    let committee_id = match obj.and_then(|m| m.get("committee_id")) {
        Some(Value::Null) => Sometimes::Present(None),
        Some(v) => Sometimes::Present(parse_uuid(Some(v))),
        None => Sometimes::Missing,
    };

    let restore_snapshot = json!({
        "title": task.title,
        "description": task.description,
        "owner_id": task.owner_id,
        "due_date": task.due_date.map(|d| d.to_string()),
        "priority": priority_str(task.priority),
        "status": task.status,
        "committee_id": task.committee_id,
    });

    tasks::change(
        user,
        &task,
        EditTask {
            revision: task.revision,
            title,
            description,
            status,
            priority,
            due_date,
            owner_id,
            committee_id,
        },
    )
    .await?;

    let updated = Task::find_or_fail(task.id).await?;
    let undo = json!({
        "task_id": task.id,
        "post_revision": updated.revision,
        "restore": restore_snapshot,
        "changed_fields": obj.map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default(),
    });
    mark_applied(user, proposal, "task", task.id, undo).await
}

async fn apply_complete_task(user: &User, proposal: AssistantProposal) -> Outcome {
    let Some(task) = target_task(user, &proposal).await? else {
        return fail_missing(user, proposal).await;
    };
    if !user.can(TaskPolicy::work, &task).await? {
        return fail_permission(user, proposal).await;
    }
    if let Some(expected) = proposal.expected_revision
        && task.revision != expected
    {
        return mark_stale(user, proposal, json!({ "title": task.title, "status": task.status })).await;
    }

    // Adding a subtask leaves the task's revision alone. A card made before this was counted has nothing to compare.
    let open_subtasks = json!(tasks::open_subtasks(&task).count().await?);
    let shown = &proposal.before_snapshot.0["open_subtasks"];
    if !shown.is_null() && *shown != open_subtasks {
        return mark_stale(
            user,
            proposal,
            json!({ "title": task.title, "status": task.status, "open_subtasks": open_subtasks }),
        )
        .await;
    }

    let op = laravel::str::uuid7();
    let outcome = tasks::complete_for(user, &task, task.revision, op, true).await?;
    if outcome == Completion::Stale {
        let fresh = Task::find_or_fail(task.id).await?;
        return mark_stale(user, proposal, json!({ "title": fresh.title, "status": fresh.status })).await;
    }

    let updated = Task::find_or_fail(task.id).await?;
    let undo = json!({
        "task_id": task.id,
        "post_revision": updated.revision,
        "op": op,
    });
    mark_applied(user, proposal, "task", task.id, undo).await
}

async fn apply_reopen_task(user: &User, proposal: AssistantProposal) -> Outcome {
    let Some(task) = target_task(user, &proposal).await? else {
        return fail_missing(user, proposal).await;
    };
    if !user.can(TaskPolicy::work, &task).await? {
        return fail_permission(user, proposal).await;
    }
    if let Some(expected) = proposal.expected_revision
        && task.revision != expected
    {
        return mark_stale(user, proposal, json!({ "title": task.title, "status": task.status })).await;
    }

    tasks::reopen_for(user, &task, task.revision).await?;
    let updated = Task::find_or_fail(task.id).await?;
    let undo = json!({
        "task_id": task.id,
        "post_revision": updated.revision,
    });
    mark_applied(user, proposal, "task", task.id, undo).await
}

async fn apply_draft_note(user: &User, proposal: AssistantProposal, payload: &Value) -> Outcome {
    if !user.can(NotePolicy::create, ()).await? {
        return fail_permission(user, proposal).await;
    }

    let title = payload
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    let content = payload
        .get("content")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let note_type = parse_note_type(payload.get("note_type"));
    let note_date = parse_date(payload.get("note_date"));
    let committee_id = parse_uuid(payload.get("committee_id"));

    if let Some(cid) = committee_id
        && committees::authorize_work(user, cid).await.is_err()
    {
        return fail_permission(user, proposal).await;
    }

    let created = notes::add(
        user,
        NewNote {
            title,
            content,
            note_type,
            note_date,
            committee_id,
        },
    )
    .await?;

    let undo = json!({
        "created_id": created.id,
        "revision": created.revision,
    });
    mark_applied(user, proposal, "note", created.id, undo).await
}

async fn apply_update_note(user: &User, proposal: AssistantProposal, payload: &Value) -> Outcome {
    let Some(note_id) = proposal.target_entity_id else {
        return fail_missing(user, proposal).await;
    };
    let Some(note) = Note::find(note_id).await? else {
        return fail_missing(user, proposal).await;
    };
    if note.deleted_at.is_some() || !user.can(NotePolicy::view, &note).await? {
        return fail_missing(user, proposal).await;
    }
    if !user.can(NotePolicy::update, &note).await? {
        return fail_permission(user, proposal).await;
    }
    if let Some(expected) = proposal.expected_revision
        && note.revision != expected
    {
        return mark_stale(
            user,
            proposal,
            json!({
                "title": note.title,
                "content": note.content.unwrap_or_default(),
            }),
        )
        .await;
    }

    let restore_title = note.title.clone();
    let restore_content = note.content.clone();

    let next_title = match payload
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(t) => Sometimes::Present(t.to_owned()),
        None => Sometimes::Missing,
    };
    let next_content = match payload.get("content").and_then(Value::as_str) {
        Some(c) => Sometimes::Present(Some(c.to_owned())),
        None => Sometimes::Missing,
    };

    let next_revision = notes::change(
        user,
        &note,
        EditNote {
            revision: note.revision,
            title: next_title,
            content: next_content,
            note_type: Sometimes::Missing,
            note_date: Sometimes::Missing,
            committee_id: Sometimes::Missing,
            tags: Sometimes::Missing,
        },
    )
    .await?;

    let undo = json!({
        "note_id": note.id,
        "post_revision": next_revision,
        "restore_title": restore_title,
        "restore_content": restore_content,
    });
    mark_applied(user, proposal, "note", note.id, undo).await
}

async fn apply_add_kpi_reading(user: &User, proposal: AssistantProposal, payload: &Value) -> Outcome {
    let Some(kpi) = target_kpi(user, &proposal).await? else {
        return fail_missing(user, proposal).await;
    };
    if !user.can(KpiPolicy::record_reading, &kpi).await? {
        return fail_permission(user, proposal).await;
    }

    let Some(value) = payload["value"].as_str().and_then(kpis::target_amount) else {
        return fail_validation(user, proposal, "value").await;
    };
    let Some(reading_date) = parse_date(payload.get("reading_date")) else {
        return fail_validation(user, proposal, "reading_date").await;
    };
    let note = payload
        .get("note")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let existing_before = reading_on(&kpi, reading_date).await?;

    // A reading is replaced only when the card showed that very reading. The card names the date it showed one for.
    let shown = proposal.warnings.0.iter().any(|warning| {
        warning.code == "duplicate_reading_date" && warning.source_text == Some(reading_date.to_string())
    });
    if let Some(existing) = existing_before.as_ref()
        && (!shown || proposal.expected_revision != Some(existing.revision))
    {
        return mark_stale(
            user,
            proposal,
            json!({
                "kpi_name": kpi.name,
                "unit": kpi.unit,
                "existing_date_value": existing.value.to_string(),
            }),
        )
        .await;
    }

    let had_existing = existing_before.is_some();
    let prev_value = existing_before.as_ref().map(|r| r.value.to_string());
    let prev_note = existing_before.as_ref().and_then(|r| r.note.clone());

    kpis::record_reading(
        user,
        &kpi,
        NewReading {
            reading_date,
            value,
            note,
            overwrite: had_existing,
        },
    )
    .await?;

    let saved_reading = reading_on(&kpi, reading_date).await?;

    let undo = json!({
        "kpi_id": kpi.id,
        "reading_id": saved_reading.as_ref().map(|r| r.id),
        "post_revision": saved_reading.as_ref().map(|r| r.revision),
        "reading_date": reading_date.to_string(),
        "overwrote_existing": had_existing,
        "prev_value": prev_value,
        "prev_note": prev_note,
    });
    mark_applied(user, proposal, "kpi", kpi.id, undo).await
}

async fn apply_add_comment(user: &User, proposal: AssistantProposal, payload: &Value) -> Outcome {
    let entity_type = payload
        .get("entity_type")
        .and_then(Value::as_str)
        .or(proposal.target_entity_type.as_deref())
        .unwrap_or("")
        .to_owned();
    let Some(entity_id) = parse_uuid(payload.get("entity_id")).or(proposal.target_entity_id) else {
        return fail_missing(user, proposal).await;
    };
    let body = payload
        .get("body")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_owned();

    if comments::commentable(user, &entity_type, entity_id).await.is_err() {
        return fail_permission(user, proposal).await;
    }

    let created = comments::create_comment(
        user,
        NewComment {
            entity_type: entity_type.clone(),
            entity_id,
            body,
        },
    )
    .await?;

    let undo = json!({
        "comment_id": created.id,
    });
    mark_applied(user, proposal, &entity_type, entity_id, undo).await
}

/// The KPI edit that changes nothing but its owner.
fn owner_edit(revision: i64, owner_id: Option<Uuid>) -> EditKpi {
    EditKpi {
        revision,
        name: Sometimes::Missing,
        unit: Sometimes::Missing,
        direction: Sometimes::Missing,
        frequency: Sometimes::Missing,
        category: Sometimes::Missing,
        objective_id: Sometimes::Missing,
        owner_id: Sometimes::Present(owner_id),
        notes: Sometimes::Missing,
        reminders_enabled: Sometimes::Missing,
    }
}

async fn owner_snapshot(kpi: &Kpi) -> laravel::Result<Value> {
    let owner_name = match kpi.owner_id {
        Some(id) => Person::find(id).await?.map(|person| person_display(&person)),
        None => None,
    };

    Ok(json!({ "owner_id": kpi.owner_id, "owner_name": owner_name }))
}

async fn apply_update_kpi_owner(user: &User, proposal: AssistantProposal, payload: &Value) -> Outcome {
    let Some(kpi) = target_kpi(user, &proposal).await? else {
        return fail_missing(user, proposal).await;
    };
    if !user.can(KpiPolicy::update, &kpi).await? {
        return fail_permission(user, proposal).await;
    }

    let owner_id = parse_uuid(payload.get("owner_id"));
    let assignable = match owner_id {
        Some(id) => {
            Person::query()
                .filter(Person::id.eq(id) & Person::assignable())
                .exists()
                .await?
        }
        None => false,
    };
    if !assignable {
        return fail_validation(user, proposal, "owner_id").await;
    }

    let expected = proposal.expected_revision.unwrap_or(kpi.revision);
    if kpi.revision != expected || !kpis::update(user, &kpi, owner_edit(expected, owner_id)).await? {
        let fresh = Kpi::find_or_fail(kpi.id).await?;
        let snapshot = owner_snapshot(&fresh).await?;
        return mark_stale(user, proposal, snapshot).await;
    }

    let updated = Kpi::find_or_fail(kpi.id).await?;
    let undo = json!({
        "post_revision": updated.revision,
        "restore_owner_id": kpi.owner_id,
    });
    mark_applied(user, proposal, "kpi", kpi.id, undo).await
}

/// One period of a card's targets, with the figure it holds.
struct TargetRow {
    key: Value,
    year: i32,
    period: i32,
    value: Option<Decimal>,
}

fn target_rows(rows: Option<&Value>, field: &str) -> Vec<TargetRow> {
    let whole = |value: &Value| value.as_i64().and_then(|number| i32::try_from(number).ok());

    rows.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            Some(TargetRow {
                key: row["key"].clone(),
                year: whole(&row["year"])?,
                period: whole(&row["period"])?,
                value: row[field].as_str().and_then(kpis::target_amount),
            })
        })
        .collect()
}

async fn held_target(kpi: &Kpi, year: i32, period: i32) -> laravel::Result<Option<Decimal>> {
    let held = KpiTarget::query()
        .filter(
            KpiTarget::kpi_id.eq(kpi.id) & KpiTarget::year.eq(year) & KpiTarget::period.eq(period) & KpiTarget::live(),
        )
        .first()
        .await?;

    Ok(held.map(|target| target.target_value))
}

/// ASST-W08: write exactly the periods the card showed, and only while each still holds the figure it showed.
async fn apply_set_kpi_targets(user: &User, proposal: AssistantProposal, payload: &Value) -> Outcome {
    let Some(kpi) = target_kpi(user, &proposal).await? else {
        return fail_missing(user, proposal).await;
    };
    if !user.can(KpiPolicy::set_targets, &kpi).await? {
        return fail_permission(user, proposal).await;
    }

    let rows = target_rows(payload.get("targets"), "target_value");
    let seen = proposal.before_snapshot.0["targets"].clone();
    let shown = |key: &Value| {
        seen.as_array()
            .into_iter()
            .flatten()
            .find(|row| &row["key"] == key)
            .and_then(|row| row["target_value"].as_str())
            .and_then(kpis::target_amount)
    };
    // The same number names another period, or another amount, once the cadence or the unit changes.
    let mut stale = payload["frequency"] != json!(kpi.frequency) || payload["unit"] != json!(kpi.unit);
    let mut fresh = Vec::with_capacity(rows.len());
    let mut undo = Vec::with_capacity(rows.len());

    for row in &rows {
        let held = held_target(&kpi, row.year, row.period).await?;
        stale |= held != shown(&row.key);
        fresh.push(json!({ "key": row.key, "target_value": held.as_ref().map(|value| value.to_string()) }));
        undo.push(json!({
            "key": row.key,
            "year": row.year,
            "period": row.period,
            "before": held.as_ref().map(|value| value.to_string()),
            "after": row.value.as_ref().map(|value| value.to_string()),
        }));
    }

    if stale {
        return mark_stale(user, proposal, json!({ "targets": fresh })).await;
    }

    let changes = rows
        .into_iter()
        .map(|row| TargetChange {
            year: row.year,
            period: row.period,
            target_value: row.value,
        })
        .collect();
    if kpis::set_targets(user, &kpi, changes).await? != TargetsWrite::Done {
        return fail_validation(user, proposal, "targets").await;
    }

    let undo = json!({ "frequency": kpi.frequency, "targets": undo });
    mark_applied(user, proposal, "kpi", kpi.id, undo).await
}

/// ASST-W02, ASST-W05: discard one pending proposal without touching any workspace data.
pub async fn discard_proposal(user: &User, proposal: AssistantProposal) -> Outcome {
    user.authorize(AssistantProposalPolicy::update, &proposal).await?;

    db::transaction(async |_| {
        let Some(mut proposal) = hold(&proposal, AssistantProposalStatus::Pending).await? else {
            return Ok(Err(ProposalActionError::AlreadySettled));
        };

        let now: Option<Timestamp> = Some(laravel::now().into());
        update!(proposal {
            status: AssistantProposalStatus::Discarded,
            discarded_at: now,
        })
        .await?;

        audit_proposal(user, &proposal, "discarded", None).await?;
        Ok(Ok(hydrate_one(user, proposal).await?))
    })
    .await
}

/// Take an applied card's change back. `false`, with nothing written, when the record changed again since.
async fn reverse(user: &User, proposal: &AssistantProposal) -> laravel::Result<bool> {
    let undo = &proposal.undo_data.0;

    Ok(match proposal.kind {
        AssistantProposalKind::CreateTask | AssistantProposalKind::CreateSubtask => {
            let Some(created_id) = parse_uuid(undo.get("created_id")) else {
                return Ok(false);
            };
            let Some(rev) = undo.get("revision").and_then(Value::as_i64) else {
                return Ok(false);
            };
            let Some(task) = Task::find(created_id).await? else {
                return Ok(false);
            };
            if task.deleted_at.is_some() || task.revision != rev {
                return Ok(false);
            }
            tasks::delete(user, &task, rev, laravel::str::uuid7(), None).await? == Write::Done
        }
        AssistantProposalKind::UpdateTask => {
            let Some(task_id) = parse_uuid(undo.get("task_id")) else {
                return Ok(false);
            };
            let Some(post_rev) = undo.get("post_revision").and_then(Value::as_i64) else {
                return Ok(false);
            };
            let Some(task) = Task::find(task_id).await? else {
                return Ok(false);
            };
            if task.deleted_at.is_some() || task.revision != post_rev {
                return Ok(false);
            }
            let restore = undo.get("restore").and_then(Value::as_object);
            let changed: Vec<&str> = undo
                .get("changed_fields")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();

            let title = if changed.contains(&"title") {
                restore
                    .and_then(|m| m.get("title"))
                    .and_then(Value::as_str)
                    .map(|s| Sometimes::Present(s.to_owned()))
                    .unwrap_or(Sometimes::Missing)
            } else {
                Sometimes::Missing
            };
            let description = if changed.contains(&"description") {
                Sometimes::Present(
                    restore
                        .and_then(|m| m.get("description"))
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                )
            } else {
                Sometimes::Missing
            };
            let owner_id = if changed.contains(&"owner_id") {
                Sometimes::Present(parse_uuid(restore.and_then(|m| m.get("owner_id"))))
            } else {
                Sometimes::Missing
            };
            let due_date = if changed.contains(&"due_date") {
                Sometimes::Present(parse_date(restore.and_then(|m| m.get("due_date"))))
            } else {
                Sometimes::Missing
            };
            let priority = if changed.contains(&"priority") {
                Sometimes::Present(parse_priority(restore.and_then(|m| m.get("priority"))))
            } else {
                Sometimes::Missing
            };
            let status = if changed.contains(&"status") {
                parse_open_status(restore.and_then(|m| m.get("status")))
                    .map(Sometimes::Present)
                    .unwrap_or(Sometimes::Missing)
            } else {
                Sometimes::Missing
            };
            let committee_id = if changed.contains(&"committee_id") {
                Sometimes::Present(parse_uuid(restore.and_then(|m| m.get("committee_id"))))
            } else {
                Sometimes::Missing
            };

            tasks::change(
                user,
                &task,
                EditTask {
                    revision: post_rev,
                    title,
                    description,
                    status,
                    priority,
                    due_date,
                    owner_id,
                    committee_id,
                },
            )
            .await?;
            true
        }
        AssistantProposalKind::CompleteTask => {
            let Some(task_id) = parse_uuid(undo.get("task_id")) else {
                return Ok(false);
            };
            let Some(post_rev) = undo.get("post_revision").and_then(Value::as_i64) else {
                return Ok(false);
            };
            let Some(task) = Task::find(task_id).await? else {
                return Ok(false);
            };
            if task.deleted_at.is_some() || task.revision != post_rev {
                return Ok(false);
            }
            // Subtasks completed with it, and the status each task had, come back with it.
            match parse_uuid(undo.get("op")) {
                Some(op) => {
                    user.can(TaskPolicy::work, &task).await?
                        && tasks::undo_completion(user, &task, op).await? == Write::Done
                }
                // Applied before the card kept the completion's id.
                None => {
                    tasks::reopen_for(user, &task, post_rev).await?;
                    true
                }
            }
        }
        AssistantProposalKind::ReopenTask => {
            let Some(task_id) = parse_uuid(undo.get("task_id")) else {
                return Ok(false);
            };
            let Some(post_rev) = undo.get("post_revision").and_then(Value::as_i64) else {
                return Ok(false);
            };
            let Some(task) = Task::find(task_id).await? else {
                return Ok(false);
            };
            if task.deleted_at.is_some() || task.revision != post_rev {
                return Ok(false);
            }
            tasks::complete_for(user, &task, post_rev, laravel::str::uuid7(), true).await? == Completion::Done
        }
        AssistantProposalKind::DraftNote => {
            let Some(created_id) = parse_uuid(undo.get("created_id")) else {
                return Ok(false);
            };
            let Some(rev) = undo.get("revision").and_then(Value::as_i64) else {
                return Ok(false);
            };
            let Some(note) = Note::find(created_id).await? else {
                return Ok(false);
            };
            if note.deleted_at.is_some() || note.revision != rev {
                return Ok(false);
            }
            notes::delete(user, &note, rev, laravel::str::uuid7()).await?
        }
        AssistantProposalKind::UpdateNote => {
            let Some(note_id) = parse_uuid(undo.get("note_id")) else {
                return Ok(false);
            };
            let Some(post_rev) = undo.get("post_revision").and_then(Value::as_i64) else {
                return Ok(false);
            };
            let Some(note) = Note::find(note_id).await? else {
                return Ok(false);
            };
            if note.deleted_at.is_some() || note.revision != post_rev {
                return Ok(false);
            }
            let restore_title = undo
                .get("restore_title")
                .and_then(Value::as_str)
                .map(|s| Sometimes::Present(s.to_owned()))
                .unwrap_or(Sometimes::Missing);
            let restore_content =
                Sometimes::Present(undo.get("restore_content").and_then(Value::as_str).map(str::to_owned));
            notes::change(
                user,
                &note,
                EditNote {
                    revision: post_rev,
                    title: restore_title,
                    content: restore_content,
                    note_type: Sometimes::Missing,
                    note_date: Sometimes::Missing,
                    committee_id: Sometimes::Missing,
                    tags: Sometimes::Missing,
                },
            )
            .await?;
            true
        }
        AssistantProposalKind::AddKpiReading => {
            let Some(kpi_id) = parse_uuid(undo.get("kpi_id")) else {
                return Ok(false);
            };
            let Some(reading_id) = parse_uuid(undo.get("reading_id")) else {
                return Ok(false);
            };
            let Some(post_rev) = undo.get("post_revision").and_then(Value::as_i64) else {
                return Ok(false);
            };
            let Some(kpi) = Kpi::find(kpi_id).await? else {
                return Ok(false);
            };
            let Some(reading) = KpiReading::find(reading_id).await? else {
                return Ok(false);
            };
            if reading.deleted_at.is_some()
                || reading.revision != post_rev
                || !user.can(KpiPolicy::record_reading, &kpi).await?
            {
                return Ok(false);
            }
            let overwrote = undo.get("overwrote_existing").and_then(Value::as_bool).unwrap_or(false);
            if overwrote {
                let Some(prev_val) = undo
                    .get("prev_value")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse::<Decimal>().ok())
                else {
                    return Ok(false);
                };
                let Some(reading_date) = parse_date(undo.get("reading_date")) else {
                    return Ok(false);
                };
                let prev_note = undo.get("prev_note").and_then(Value::as_str).map(str::to_owned);
                kpis::record_reading(
                    user,
                    &kpi,
                    NewReading {
                        reading_date,
                        value: prev_val,
                        note: prev_note,
                        overwrite: true,
                    },
                )
                .await?;
            } else {
                kpis::remove_reading(user, &kpi, &reading).await?;
            }
            true
        }
        AssistantProposalKind::AddComment => {
            let Some(comment_id) = parse_uuid(undo.get("comment_id")) else {
                return Ok(false);
            };
            let Some(comment) = Comment::find(comment_id).await? else {
                return Ok(false);
            };
            comments::remove(&comment).await?;
            true
        }
        AssistantProposalKind::UpdateKpiOwner => {
            let kpi = match proposal.target_entity_id {
                Some(id) => Kpi::find(id).await?,
                None => None,
            };
            let (Some(kpi), Some(post_rev)) = (kpi, undo.get("post_revision").and_then(Value::as_i64)) else {
                return Ok(false);
            };
            if kpi.revision != post_rev || !user.can(KpiPolicy::update, &kpi).await? {
                return Ok(false);
            }
            let previous = parse_uuid(undo.get("restore_owner_id"));
            kpis::update(user, &kpi, owner_edit(post_rev, previous)).await?
        }
        AssistantProposalKind::SetKpiTargets => {
            let kpi = match proposal.target_entity_id {
                Some(id) => Kpi::find(id).await?,
                None => None,
            };
            let Some(kpi) = kpi else {
                return Ok(false);
            };
            if undo["frequency"] != json!(kpi.frequency) || !user.can(KpiPolicy::set_targets, &kpi).await? {
                return Ok(false);
            }
            for row in target_rows(undo.get("targets"), "after") {
                if held_target(&kpi, row.year, row.period).await? != row.value {
                    return Ok(false);
                }
            }
            // A period that had no target goes back to having none.
            let previous = target_rows(undo.get("targets"), "before")
                .into_iter()
                .map(|row| TargetChange {
                    year: row.year,
                    period: row.period,
                    target_value: row.value,
                })
                .collect();
            kpis::set_targets(user, &kpi, previous).await? == TargetsWrite::Done
        }
    })
}

/// ASST-W06, ASST-W05: reverse an applied proposal within the undo path, checking if the record changed again.
pub async fn undo_proposal(user: &User, proposal: AssistantProposal) -> Outcome {
    user.authorize(AssistantProposalPolicy::update, &proposal).await?;

    db::transaction(async |_| {
        let Some(mut proposal) = hold(&proposal, AssistantProposalStatus::Applied).await? else {
            return Ok(Err(ProposalActionError::AlreadySettled));
        };

        if !Box::pin(reverse(user, &proposal)).await? {
            let view = hydrate_one(user, proposal).await?;
            return Ok(Err(ProposalActionError::UndoConflict {
                target: view.result.or(view.target),
            }));
        }

        let now: Option<Timestamp> = Some(laravel::now().into());
        update!(proposal {
            status: AssistantProposalStatus::Undone,
            undone_at: now,
        })
        .await?;

        audit_proposal(user, &proposal, "undone", None).await?;
        Ok(Ok(hydrate_one(user, proposal).await?))
    })
    .await
}

/// ASST-W07: apply all pending proposals on one grouped multi-record turn in order.
pub async fn apply_all_for_turn(
    user: &User,
    turn: &AssistantTurn,
    edits_by_id: HashMap<Uuid, Value>,
) -> laravel::Result<Vec<AssistantProposalView>> {
    let thread = AssistantThread::find(turn.thread_id).await?.or_abort(404)?;
    user.authorize(AssistantThreadPolicy::update, &thread).await?;

    let rows = AssistantProposal::query()
        .filter(AssistantProposal::owned_by(user.id) & AssistantProposal::turn_id.eq(turn.id))
        .order_by(AssistantProposal::position.asc())
        .order_by(AssistantProposal::created_at.asc())
        .get()
        .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        if row.status != AssistantProposalStatus::Pending {
            out.push(hydrate_one(user, row).await?);
            continue;
        }
        let id = row.id;
        let edits = edits_by_id.get(&id).cloned();
        let view = match apply_proposal(user, row, edits).await {
            Ok(Ok(view)) => view,
            Ok(Err(
                ProposalActionError::PermissionDenied(view)
                | ProposalActionError::ValidationFailed { proposal: view, .. }
                | ProposalActionError::Stale(view)
                | ProposalActionError::NotFound(view),
            )) => *view,
            // Another click settled it first: show what it became.
            Ok(Err(ProposalActionError::AlreadySettled | ProposalActionError::UndoConflict { .. })) => {
                hydrate_one(user, AssistantProposal::find_or_fail(id).await?).await?
            }
            // Nothing of this row was saved; the rows after it still get their turn.
            Err(error) => {
                if error.status().is_server_error() {
                    laravel::report(error);
                }
                let row = AssistantProposal::find_or_fail(id).await?;
                db::transaction(async |_| match hold(&row, AssistantProposalStatus::Pending).await? {
                    Some(row) => mark_failed(user, row, "error").await,
                    None => hydrate_one(user, AssistantProposal::find_or_fail(id).await?).await,
                })
                .await?
            }
        };
        out.push(view);
    }

    Ok(out)
}
