use std::collections::HashMap;

use laravel::db::Json as DbJson;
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
use crate::actions::kpis::{self, NewReading};
use crate::actions::notes::{self, EditNote, NewNote};
use crate::actions::tasks::{self, Completion, EditTask, NewTask, Write};
use crate::ai::tools::assistant::DraftProposal;
use crate::models::{
    AssistantCitationRef, AssistantProposal, AssistantProposalKind, AssistantProposalPolicy, AssistantProposalStatus,
    AssistantProposalWarning, AssistantThread, AssistantThreadPolicy, AssistantTurn, Comment, Committee, Kpi,
    KpiPolicy, KpiReading, Note, NotePolicy, NoteType, Person, ProposalDuplicateRef, Task, TaskPolicy, TaskPriority,
    TaskStatus, User,
};
use crate::support::tasks::today;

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
    NotFound,
    UndoConflict {
        target: Option<AssistantCitationRef>,
    },
}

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

fn status_str(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Inbox => "inbox",
        TaskStatus::NextAction => "next_action",
        TaskStatus::WaitingOn => "waiting_on",
        TaskStatus::Someday => "someday",
        TaskStatus::Completed => "completed",
        TaskStatus::Closed => "closed",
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
    for (idx, draft) in drafts.into_iter().enumerate() {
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
            AssistantProposalKind::AddKpiReading => &["value", "reading_date", "note", "overwrite"],
            AssistantProposalKind::AddComment => &["body"],
        };

        for key in allowed {
            if let Some(val) = edit_map.get(*key) {
                map.insert((*key).to_owned(), val.clone());
            }
        }
    }

    // Re-resolve owner_name if owner_id was edited/picked.
    if matches!(
        kind,
        AssistantProposalKind::CreateTask | AssistantProposalKind::UpdateTask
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
        AssistantProposalKind::CreateTask | AssistantProposalKind::DraftNote => {
            let title = map.get("title").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if title.is_empty() {
                next_warnings.push(AssistantProposalWarning {
                    code: "missing_required".to_owned(),
                    blocking: true,
                    field: Some("title".to_owned()),
                    resolved_value: None,
                    source_text: None,
                    candidates: Vec::new(),
                    duplicates: Vec::new(),
                });
            }
        }
        AssistantProposalKind::UpdateTask => {
            if let Some(raw_title) = map.get("title").and_then(Value::as_str)
                && raw_title.trim().is_empty()
            {
                next_warnings.push(AssistantProposalWarning {
                    code: "missing_required".to_owned(),
                    blocking: true,
                    field: Some("title".to_owned()),
                    resolved_value: None,
                    source_text: None,
                    candidates: Vec::new(),
                    duplicates: Vec::new(),
                });
            }
        }
        AssistantProposalKind::AddKpiReading => {
            let val = map.get("value").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if val.is_empty() || val.parse::<Decimal>().is_err() {
                next_warnings.push(AssistantProposalWarning {
                    code: "missing_required".to_owned(),
                    blocking: true,
                    field: Some("value".to_owned()),
                    resolved_value: None,
                    source_text: None,
                    candidates: Vec::new(),
                    duplicates: Vec::new(),
                });
            }
        }
        AssistantProposalKind::AddComment => {
            let body = map.get("body").and_then(Value::as_str).map(str::trim).unwrap_or("");
            if body.is_empty() {
                next_warnings.push(AssistantProposalWarning {
                    code: "missing_required".to_owned(),
                    blocking: true,
                    field: Some("body".to_owned()),
                    resolved_value: None,
                    source_text: None,
                    candidates: Vec::new(),
                    duplicates: Vec::new(),
                });
            }
        }
        _ => {}
    }

    Ok((Value::Object(map), next_warnings))
}

/// ASST-W02, ASST-W04, ASST-W05: validate, re-authorize, version-check, and apply one server-stored proposal.
pub async fn apply_proposal(
    user: &User,
    mut proposal: AssistantProposal,
    edits: Option<Value>,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    user.authorize(AssistantProposalPolicy::update, &proposal).await?;

    if proposal.status != AssistantProposalStatus::Pending {
        return Ok(Err(ProposalActionError::AlreadySettled));
    }

    let (merged_payload, next_warnings) =
        merge_edits(proposal.kind, &proposal.payload.0, edits.as_ref(), &proposal.warnings.0).await?;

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

    match proposal.kind {
        AssistantProposalKind::CreateTask => apply_create_task(user, proposal, &merged_payload).await,
        AssistantProposalKind::UpdateTask => apply_update_task(user, proposal, &merged_payload).await,
        AssistantProposalKind::CompleteTask => apply_complete_task(user, proposal).await,
        AssistantProposalKind::ReopenTask => apply_reopen_task(user, proposal).await,
        AssistantProposalKind::DraftNote => apply_draft_note(user, proposal, &merged_payload).await,
        AssistantProposalKind::UpdateNote => apply_update_note(user, proposal, &merged_payload).await,
        AssistantProposalKind::AddKpiReading => apply_add_kpi_reading(user, proposal, &merged_payload).await,
        AssistantProposalKind::AddComment => apply_add_comment(user, proposal, &merged_payload).await,
    }
}

async fn fail_permission(
    user: &User,
    mut proposal: AssistantProposal,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    update!(proposal {
        status: AssistantProposalStatus::Failed,
        error_code: Some("permission_denied".to_owned()),
    })
    .await?;
    audit_proposal(user, &proposal, "failed", Some("permission_denied")).await?;
    let view = hydrate_one(user, proposal).await?;
    Ok(Err(ProposalActionError::PermissionDenied(Box::new(view))))
}

async fn mark_stale(
    user: &User,
    mut proposal: AssistantProposal,
    fresh_snapshot: Value,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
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

async fn apply_create_task(
    user: &User,
    mut proposal: AssistantProposal,
    payload: &Value,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    if !user.can(TaskPolicy::create, ()).await? {
        return fail_permission(user, proposal).await;
    }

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

    let created = tasks::add(
        user,
        NewTask {
            title,
            description,
            status: TaskStatus::Inbox,
            priority,
            due_date,
            parent_id: None,
            owner_id,
            committee_id,
            source_note_id,
        },
    )
    .await?;

    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Applied,
        result_entity_type: Some("task".to_owned()),
        result_entity_id: Some(created.id),
        undo_data: DbJson(json!({
            "created_id": created.id,
            "revision": created.revision,
        })),
        error_code: None,
        applied_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "applied", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
}

async fn apply_update_task(
    user: &User,
    mut proposal: AssistantProposal,
    payload: &Value,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    let Some(task_id) = proposal.target_entity_id else {
        return Ok(Err(ProposalActionError::NotFound));
    };
    let Some(task) = Task::find(task_id).await? else {
        return Ok(Err(ProposalActionError::NotFound));
    };
    if task.deleted_at.is_some() || !user.can(TaskPolicy::view, &task).await? {
        return Ok(Err(ProposalActionError::NotFound));
    }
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
                "status": status_str(task.status),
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
        "status": status_str(task.status),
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
    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Applied,
        result_entity_type: Some("task".to_owned()),
        result_entity_id: Some(task.id),
        undo_data: DbJson(json!({
            "task_id": task.id,
            "post_revision": updated.revision,
            "restore": restore_snapshot,
            "changed_fields": obj.map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default(),
        })),
        error_code: None,
        applied_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "applied", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
}

async fn apply_complete_task(
    user: &User,
    mut proposal: AssistantProposal,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    let Some(task_id) = proposal.target_entity_id else {
        return Ok(Err(ProposalActionError::NotFound));
    };
    let Some(task) = Task::find(task_id).await? else {
        return Ok(Err(ProposalActionError::NotFound));
    };
    if task.deleted_at.is_some() || !user.can(TaskPolicy::view, &task).await? {
        return Ok(Err(ProposalActionError::NotFound));
    }
    if !user.can(TaskPolicy::work, &task).await? {
        return fail_permission(user, proposal).await;
    }
    if let Some(expected) = proposal.expected_revision
        && task.revision != expected
    {
        return mark_stale(
            user,
            proposal,
            json!({ "title": task.title, "status": status_str(task.status) }),
        )
        .await;
    }

    let op = laravel::str::uuid7();
    let outcome = tasks::complete_for(user, &task, task.revision, op, true).await?;
    if outcome == Completion::Stale {
        let fresh = Task::find_or_fail(task.id).await?;
        return mark_stale(
            user,
            proposal,
            json!({ "title": fresh.title, "status": status_str(fresh.status) }),
        )
        .await;
    }

    let updated = Task::find_or_fail(task.id).await?;
    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Applied,
        result_entity_type: Some("task".to_owned()),
        result_entity_id: Some(task.id),
        undo_data: DbJson(json!({
            "task_id": task.id,
            "post_revision": updated.revision,
        })),
        error_code: None,
        applied_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "applied", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
}

async fn apply_reopen_task(
    user: &User,
    mut proposal: AssistantProposal,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    let Some(task_id) = proposal.target_entity_id else {
        return Ok(Err(ProposalActionError::NotFound));
    };
    let Some(task) = Task::find(task_id).await? else {
        return Ok(Err(ProposalActionError::NotFound));
    };
    if task.deleted_at.is_some() || !user.can(TaskPolicy::view, &task).await? {
        return Ok(Err(ProposalActionError::NotFound));
    }
    if !user.can(TaskPolicy::work, &task).await? {
        return fail_permission(user, proposal).await;
    }
    if let Some(expected) = proposal.expected_revision
        && task.revision != expected
    {
        return mark_stale(
            user,
            proposal,
            json!({ "title": task.title, "status": status_str(task.status) }),
        )
        .await;
    }

    tasks::reopen_for(user, &task, task.revision).await?;
    let updated = Task::find_or_fail(task.id).await?;
    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Applied,
        result_entity_type: Some("task".to_owned()),
        result_entity_id: Some(task.id),
        undo_data: DbJson(json!({
            "task_id": task.id,
            "post_revision": updated.revision,
        })),
        error_code: None,
        applied_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "applied", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
}

async fn apply_draft_note(
    user: &User,
    mut proposal: AssistantProposal,
    payload: &Value,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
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

    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Applied,
        result_entity_type: Some("note".to_owned()),
        result_entity_id: Some(created.id),
        undo_data: DbJson(json!({
            "created_id": created.id,
            "revision": created.revision,
        })),
        error_code: None,
        applied_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "applied", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
}

async fn apply_update_note(
    user: &User,
    mut proposal: AssistantProposal,
    payload: &Value,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    let Some(note_id) = proposal.target_entity_id else {
        return Ok(Err(ProposalActionError::NotFound));
    };
    let Some(note) = Note::find(note_id).await? else {
        return Ok(Err(ProposalActionError::NotFound));
    };
    if note.deleted_at.is_some() || !user.can(NotePolicy::view, &note).await? {
        return Ok(Err(ProposalActionError::NotFound));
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

    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Applied,
        result_entity_type: Some("note".to_owned()),
        result_entity_id: Some(note.id),
        undo_data: DbJson(json!({
            "note_id": note.id,
            "post_revision": next_revision,
            "restore_title": restore_title,
            "restore_content": restore_content,
        })),
        error_code: None,
        applied_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "applied", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
}

async fn apply_add_kpi_reading(
    user: &User,
    mut proposal: AssistantProposal,
    payload: &Value,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    let Some(kpi_id) = proposal.target_entity_id else {
        return Ok(Err(ProposalActionError::NotFound));
    };
    let Some(kpi) = Kpi::find(kpi_id).await? else {
        return Ok(Err(ProposalActionError::NotFound));
    };
    if kpi.deleted_at.is_some() || !user.can(KpiPolicy::view, &kpi).await? {
        return Ok(Err(ProposalActionError::NotFound));
    }
    if !user.can(KpiPolicy::record_reading, &kpi).await? {
        return fail_permission(user, proposal).await;
    }

    let value_str = payload
        .get("value")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let Ok(decimal_value) = value_str.parse::<Decimal>() else {
        audit_proposal(user, &proposal, "failed", Some("missing_required")).await?;
        let view = hydrate_one(user, proposal).await?;
        return Ok(Err(ProposalActionError::ValidationFailed {
            field: "value".to_owned(),
            proposal: Box::new(view),
        }));
    };

    let reading_date = parse_date(payload.get("reading_date")).unwrap_or(today()?);
    let note = payload
        .get("note")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let overwrite = payload.get("overwrite").and_then(Value::as_bool).unwrap_or(false);

    let existing_before = KpiReading::query()
        .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::reading_date.eq(reading_date) & KpiReading::live())
        .first()
        .await?;

    if let (Some(expected), Some(existing)) = (proposal.expected_revision, existing_before.as_ref())
        && existing.revision != expected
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
            value: decimal_value,
            note,
            overwrite: overwrite || had_existing,
        },
    )
    .await?;

    let saved_reading = KpiReading::query()
        .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::reading_date.eq(reading_date) & KpiReading::live())
        .first()
        .await?;

    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Applied,
        result_entity_type: Some("kpi".to_owned()),
        result_entity_id: Some(kpi.id),
        undo_data: DbJson(json!({
            "kpi_id": kpi.id,
            "reading_id": saved_reading.as_ref().map(|r| r.id),
            "post_revision": saved_reading.as_ref().map(|r| r.revision),
            "reading_date": reading_date.to_string(),
            "overwrote_existing": had_existing,
            "prev_value": prev_value,
            "prev_note": prev_note,
        })),
        error_code: None,
        applied_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "applied", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
}

async fn apply_add_comment(
    user: &User,
    mut proposal: AssistantProposal,
    payload: &Value,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    let entity_type = payload
        .get("entity_type")
        .and_then(Value::as_str)
        .or(proposal.target_entity_type.as_deref())
        .unwrap_or("")
        .to_owned();
    let Some(entity_id) = parse_uuid(payload.get("entity_id")).or(proposal.target_entity_id) else {
        return Ok(Err(ProposalActionError::NotFound));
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

    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Applied,
        result_entity_type: Some(entity_type),
        result_entity_id: Some(entity_id),
        undo_data: DbJson(json!({
            "comment_id": created.id,
        })),
        error_code: None,
        applied_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "applied", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
}

/// ASST-W02, ASST-W05: discard one pending proposal without touching any workspace data.
pub async fn discard_proposal(
    user: &User,
    mut proposal: AssistantProposal,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    user.authorize(AssistantProposalPolicy::update, &proposal).await?;

    if proposal.status != AssistantProposalStatus::Pending {
        return Ok(Err(ProposalActionError::AlreadySettled));
    }

    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Discarded,
        discarded_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "discarded", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
}

/// ASST-W06, ASST-W05: reverse an applied proposal within the undo path, checking if the record changed again.
pub async fn undo_proposal(
    user: &User,
    mut proposal: AssistantProposal,
) -> laravel::Result<Result<AssistantProposalView, ProposalActionError>> {
    user.authorize(AssistantProposalPolicy::update, &proposal).await?;

    if proposal.status != AssistantProposalStatus::Applied {
        return Ok(Err(ProposalActionError::AlreadySettled));
    }

    let undo = &proposal.undo_data.0;
    let target_ref = hydrate_one(user, proposal.clone())
        .await
        .ok()
        .and_then(|v| v.result.or(v.target));

    let reversed = match proposal.kind {
        AssistantProposalKind::CreateTask => {
            let Some(created_id) = parse_uuid(undo.get("created_id")) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(rev) = undo.get("revision").and_then(Value::as_i64) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(task) = Task::find(created_id).await? else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            if task.deleted_at.is_some() || task.revision != rev {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            }
            tasks::delete(user, &task, rev, laravel::str::uuid7(), None).await? == Write::Done
        }
        AssistantProposalKind::UpdateTask => {
            let Some(task_id) = parse_uuid(undo.get("task_id")) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(post_rev) = undo.get("post_revision").and_then(Value::as_i64) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(task) = Task::find(task_id).await? else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            if task.deleted_at.is_some() || task.revision != post_rev {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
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
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(post_rev) = undo.get("post_revision").and_then(Value::as_i64) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(task) = Task::find(task_id).await? else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            if task.deleted_at.is_some() || task.revision != post_rev {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            }
            tasks::reopen_for(user, &task, post_rev).await?;
            true
        }
        AssistantProposalKind::ReopenTask => {
            let Some(task_id) = parse_uuid(undo.get("task_id")) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(post_rev) = undo.get("post_revision").and_then(Value::as_i64) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(task) = Task::find(task_id).await? else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            if task.deleted_at.is_some() || task.revision != post_rev {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            }
            tasks::complete_for(user, &task, post_rev, laravel::str::uuid7(), true).await? == Completion::Done
        }
        AssistantProposalKind::DraftNote => {
            let Some(created_id) = parse_uuid(undo.get("created_id")) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(rev) = undo.get("revision").and_then(Value::as_i64) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(note) = Note::find(created_id).await? else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            if note.deleted_at.is_some() || note.revision != rev {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            }
            notes::delete(user, &note, rev, laravel::str::uuid7()).await?
        }
        AssistantProposalKind::UpdateNote => {
            let Some(note_id) = parse_uuid(undo.get("note_id")) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(post_rev) = undo.get("post_revision").and_then(Value::as_i64) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(note) = Note::find(note_id).await? else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            if note.deleted_at.is_some() || note.revision != post_rev {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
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
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(reading_id) = parse_uuid(undo.get("reading_id")) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(post_rev) = undo.get("post_revision").and_then(Value::as_i64) else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(kpi) = Kpi::find(kpi_id).await? else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(reading) = KpiReading::find(reading_id).await? else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            if reading.deleted_at.is_some() || reading.revision != post_rev {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            }
            let overwrote = undo.get("overwrote_existing").and_then(Value::as_bool).unwrap_or(false);
            if overwrote {
                let Some(prev_val) = undo
                    .get("prev_value")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse::<Decimal>().ok())
                else {
                    return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
                };
                let Some(reading_date) = parse_date(undo.get("reading_date")) else {
                    return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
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
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            let Some(comment) = Comment::find(comment_id).await? else {
                return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
            };
            comments::remove(&comment).await?;
            true
        }
    };

    if !reversed {
        return Ok(Err(ProposalActionError::UndoConflict { target: target_ref }));
    }

    let now: Option<Timestamp> = Some(laravel::now().into());
    update!(proposal {
        status: AssistantProposalStatus::Undone,
        undone_at: now,
    })
    .await?;

    audit_proposal(user, &proposal, "undone", None).await?;
    Ok(Ok(hydrate_one(user, proposal).await?))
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
        let edits = edits_by_id.get(&row.id).cloned();
        match apply_proposal(user, row, edits).await? {
            Ok(view) => out.push(view),
            Err(
                ProposalActionError::PermissionDenied(view)
                | ProposalActionError::ValidationFailed { proposal: view, .. }
                | ProposalActionError::Stale(view),
            ) => out.push(*view),
            Err(_) => {}
        }
    }

    Ok(out)
}
