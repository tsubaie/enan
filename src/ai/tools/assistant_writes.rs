use std::collections::HashSet;

use laravel::ai::{self, Schema};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::{kpis, tasks};
use crate::ai::agents::ExecutiveAssistantAgent;
use crate::ai::tools::assistant::{
    DraftProposal, cited, live_caller, parse_date, parse_uuid, record_activity, record_draft_proposal,
};
use crate::models::{
    AssistantProposalKind, AssistantProposalWarning, Committee, CommitteePolicy, CommitteeStatus, Kpi, KpiPolicy,
    KpiReading, KpiTarget, Note, NotePolicy, Person, PersonPolicy, ProposalCandidate, ProposalDuplicateRef, Task,
    TaskPolicy, TaskStatus, User, ViewerScope,
};
use crate::support::kpis::Period;
use crate::support::search::normalize;
use crate::support::tasks::today;

/// A date the model sent. `Err` is its cue to ask: one that cannot be read is never dropped or guessed.
fn given_date(raw: Option<&str>) -> Result<Option<Date>, Value> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(given) => match given.parse::<Date>() {
            Ok(date) => Ok(Some(date)),
            Err(_) => Err(json!({
                "error": "invalid_date",
                "value": given,
                "message": "Nothing was staged. Send the date as YYYY-MM-DD, or ask the user which day they mean.",
            })),
        },
        None => Ok(None),
    }
}

const PRIORITIES: &[&str] = &["low", "medium", "high", "urgent"];
const OPEN_STATUSES: &[&str] = &["inbox", "next_action", "waiting_on", "someday"];
const NOTE_TYPES: &[&str] = &[
    "board_meeting",
    "executive_meeting",
    "sector_meeting",
    "one_on_one",
    "personal",
    "other",
];

/// One of a field's own values. `Err` names them to the model: any other is never dropped unsaid.
fn given_choice(
    field: &str,
    raw: Option<&str>,
    allowed: &'static [&'static str],
) -> Result<Option<&'static str>, Value> {
    let Some(given) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };

    match allowed.iter().find(|choice| choice.eq_ignore_ascii_case(given)) {
        Some(choice) => Ok(Some(choice)),
        None => Err(json!({
            "error": "invalid_value",
            "field": field,
            "value": given,
            "allowed": allowed,
            "message": "Nothing was staged. Send one of the allowed values, or use the tool made for this change.",
        })),
    }
}

/// An update that would leave the record as it is.
fn nothing_to_change() -> Value {
    json!({
        "error": "nothing_to_change",
        "message": "Nothing was staged. Send at least one field with its new value.",
    })
}

/// The owner's id once one person is meant, and the name the card shows.
type Owner = (Option<Uuid>, Option<String>);

/// The owner the model named by ID or name, if it named one, flagging ambiguous or unmatched names (`ASST-W03`).
/// `Err` is its cue to look again: an ID that is nobody's would take the record from its present owner.
async fn given_owner(
    raw_id: Option<&str>,
    owner_name: Option<&str>,
    warnings: &mut Vec<AssistantProposalWarning>,
) -> laravel::Result<Result<Option<Owner>, Value>> {
    let raw_id = raw_id.map(str::trim).filter(|s| !s.is_empty());
    if let Some(id) = parse_uuid(raw_id)
        && let Some(person) = Person::query()
            .filter(Person::id.eq(id) & Person::assignable())
            .first()
            .await?
    {
        return Ok(Ok(Some((Some(person.id), Some(person.name().to_owned())))));
    }

    let Some(raw_name) = owner_name.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(match raw_id {
            Some(unknown) => Err(json!({
                "error": "owner_not_found",
                "value": unknown,
                "message": "Nothing was staged. Send the person's name, or ask the user who they mean.",
            })),
            None => Ok(None),
        });
    };

    let needle = normalize(raw_name);
    let people = Person::query()
        .filter(Person::assignable() & Person::search_text.contains(needle.clone()))
        .order_by(Person::full_name.asc())
        .get()
        .await?;

    let mut exact = Vec::new();
    let mut partial = Vec::new();

    for person in &people {
        let full = normalize(&person.full_name);
        let disp = person.display_name.as_deref().map(normalize).unwrap_or_default();
        if full == needle || (!disp.is_empty() && disp == needle) {
            exact.push(person);
        } else if full.contains(&needle) || (!disp.is_empty() && disp.contains(&needle)) {
            partial.push(person);
        }
    }

    let matched = if !exact.is_empty() { exact } else { partial };

    if let [person] = matched[..] {
        return Ok(Ok(Some((Some(person.id), Some(person.name().to_owned())))));
    }

    // Several people by that name, or nobody: the card waits until one is chosen.
    warnings.push(AssistantProposalWarning {
        candidates: matched
            .into_iter()
            .take(8)
            .map(|person| ProposalCandidate {
                id: person.id,
                label: person.name().to_owned(),
                subtitle: person.role_title.clone().or_else(|| person.organization.clone()),
            })
            .collect(),
        ..warning("ambiguous_owner", true, "owner_id", Some(raw_name))
    });

    Ok(Ok(Some((None, Some(raw_name.to_owned())))))
}

/// Find likely duplicate open tasks visible to `viewer` (`ASST-W03`).
async fn find_duplicate_tasks(viewer: Option<ViewerScope>, title: &str) -> laravel::Result<Vec<ProposalDuplicateRef>> {
    let needle = normalize(title);
    let tokens: Vec<&str> = needle.split_whitespace().filter(|w| w.chars().count() >= 3).collect();
    if needle.chars().count() < 4 {
        return Ok(Vec::new());
    }

    let mut query = Task::query().filter(Task::open());
    if let Some(scope) = viewer {
        query = query.filter(Task::visible_to(Some(scope)));
    }
    let open_tasks = query.order_by(Task::updated_at.desc()).limit(120).get().await?;

    let mut matches = Vec::new();
    for task in open_tasks {
        let candidate = normalize(&task.title);
        if candidate.is_empty() {
            continue;
        }
        let overlap = if candidate == needle || candidate.contains(&needle) || needle.contains(&candidate) {
            true
        } else if tokens.len() >= 2 {
            let hits = tokens.iter().filter(|tok| candidate.contains(**tok)).count();
            hits * 2 >= tokens.len() && hits >= 2
        } else {
            false
        };

        if overlap {
            matches.push(ProposalDuplicateRef {
                entity_type: "task".to_owned(),
                id: task.id,
                title: String::new(),
            });
            if matches.len() >= 3 {
                break;
            }
        }
    }

    Ok(matches)
}

/// Find likely duplicate live notes visible to `viewer` (`ASST-W03`).
async fn find_duplicate_notes(viewer: Option<ViewerScope>, title: &str) -> laravel::Result<Vec<ProposalDuplicateRef>> {
    let needle = normalize(title);
    if needle.chars().count() < 4 {
        return Ok(Vec::new());
    }

    let mut query = Note::query().filter(Note::live());
    if let Some(scope) = viewer {
        query = query.filter(Note::visible_to(Some(scope)));
    }
    let notes = query.order_by(Note::updated_at.desc()).limit(100).get().await?;

    let mut matches = Vec::new();
    for note in notes {
        let candidate = normalize(&note.title);
        if candidate == needle
            || (needle.chars().count() >= 6 && (candidate.contains(&needle) || needle.contains(&candidate)))
        {
            matches.push(ProposalDuplicateRef {
                entity_type: "note".to_owned(),
                id: note.id,
                title: String::new(),
            });
            if matches.len() >= 3 {
                break;
            }
        }
    }

    Ok(matches)
}

/// The committee the model named, if it named one. `Err` is its cue to look again: dropping one that cannot be found
/// would take the record out of its present committee.
async fn given_committee(user: &User, raw: Option<&str>) -> laravel::Result<Result<Option<Committee>, Value>> {
    let Some(given) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(Ok(None));
    };
    let committee = match parse_uuid(Some(given)) {
        Some(id) => Committee::find(id).await?,
        None => None,
    };

    Ok(match committee {
        Some(committee) if committee.deleted_at.is_none() && user.can(CommitteePolicy::view, &committee).await? => {
            if committee.status == CommitteeStatus::Active {
                Ok(Some(committee))
            } else {
                Err(json!({
                    "error": "committee_archived",
                    "message": "Nothing was staged. Nothing new can be filed under an archived committee.",
                }))
            }
        }
        _ => Err(json!({
            "error": "committee_not_found",
            "value": given,
            "message": "Nothing was staged. Search for the committee and send its id, or ask the user which one they mean.",
        })),
    })
}

/// The note a new task comes from. Linking it changes the note, so reading it is not enough.
async fn given_source_note(user: &User, raw: Option<&str>) -> laravel::Result<Result<Option<Note>, Value>> {
    if raw.is_none_or(|raw| raw.trim().is_empty()) {
        return Ok(Ok(None));
    }
    let note = match parse_uuid(raw) {
        Some(id) => Note::find(id).await?,
        None => None,
    };

    Ok(match note {
        Some(note) if note.deleted_at.is_none() && user.can(NotePolicy::view, &note).await? => {
            if user.can(NotePolicy::update, &note).await? {
                Ok(Some(note))
            } else {
                Err(json!({
                    "error": "permission_denied",
                    "message": "Nothing was staged. Only the note's creator can link a task to it. Leave the note out, or tell the user.",
                }))
            }
        }
        _ => Err(json!({
            "error": "source_note_not_found",
            "message": "Nothing was staged. Search for the note and send its id, or leave it out.",
        })),
    })
}

fn permission_denied(message: &str) -> Value {
    json!({ "error": "permission_denied", "message": message })
}

/// One subtask of a task being created.
#[derive(Clone, Debug, Serialize, Deserialize, Schema)]
pub struct SubtaskDraft {
    /// Subtask title.
    pub title: String,
    /// Assignee full or partial name when the user names one for this subtask.
    pub owner_name: Option<String>,
    /// Due date as YYYY-MM-DD when the user gives one for this subtask.
    pub due_date: Option<String>,
}

/// One period's target.
#[derive(Clone, Debug, Serialize, Deserialize, Schema)]
pub struct PeriodTargetDraft {
    /// The exact period in the KPI's own cadence: monthly `2027-03`, quarterly `2027-Q1`, annual `2027`.
    pub period: String,
    /// Numeric target as a string in the KPI's unit, e.g. '95' for 95%.
    pub value: String,
}

fn warning(code: &str, blocking: bool, field: &str, source_text: Option<&str>) -> AssistantProposalWarning {
    AssistantProposalWarning {
        code: code.to_owned(),
        blocking,
        field: Some(field.to_owned()),
        resolved_value: None,
        source_text: source_text.map(str::to_owned),
        candidates: Vec::new(),
        duplicates: Vec::new(),
    }
}

/// The subtasks of a new task as its card holds them. `Err` is what the model must settle with the user first.
async fn resolve_subtasks(drafts: Vec<SubtaskDraft>) -> laravel::Result<Result<Vec<Value>, Value>> {
    let mut rows = Vec::with_capacity(drafts.len());

    for draft in drafts {
        let title = draft.title.trim();
        if title.is_empty() || title.chars().count() > 500 {
            return Ok(Err(json!({ "error": "invalid_subtask_title", "title": title })));
        }

        let mut unsettled = Vec::new();
        let (owner_id, owner_name) = match given_owner(None, draft.owner_name.as_deref(), &mut unsettled).await? {
            Ok(owner) => owner.unwrap_or_default(),
            Err(unknown) => return Ok(Err(unknown)),
        };
        if let Some(ambiguous) = unsettled.pop() {
            return Ok(Err(json!({
                "error": "ambiguous_subtask_owner",
                "subtask": title,
                "name": ambiguous.source_text,
                "candidates": ambiguous.candidates,
                "message": "Nothing was staged. Ask the user which person they mean.",
            })));
        }

        let due_date = parse_date(draft.due_date.as_deref());
        if due_date.is_none() && draft.due_date.as_deref().is_some_and(|raw| !raw.trim().is_empty()) {
            return Ok(Err(json!({ "error": "invalid_due_date", "subtask": title })));
        }

        rows.push(json!({
            "key": rows.len().to_string(),
            "title": title,
            "owner_id": owner_id,
            "owner_name": owner_name,
            "due_date": due_date.map(|date| date.to_string()),
        }));
    }

    Ok(Ok(rows))
}

/// 1. Stage an Action Proposal Card to create a new task. Nothing is saved until the user taps Apply.
/// Pass due_date in YYYY-MM-DD format and include due_date_source if the user used a relative phrase.
#[ai::tool(name = "propose_create_task", sequential)]
#[allow(clippy::too_many_arguments)]
pub async fn propose_create_task(
    agent: &ExecutiveAssistantAgent,
    /// Task title.
    title: Option<String>,
    /// Optional task description.
    description: Option<String>,
    /// Assignee full or partial name when mentioned by user.
    owner_name: Option<String>,
    /// Assignee person UUID if already known.
    owner_id: Option<String>,
    /// Due date as YYYY-MM-DD.
    due_date: Option<String>,
    /// Original relative date phrase from user if resolved, e.g. 'قبل نهاية الأسبوع'.
    due_date_source: Option<String>,
    /// Optional priority: low, medium, high, urgent.
    priority: Option<String>,
    /// Optional committee UUID.
    committee_id: Option<String>,
    /// Optional source note UUID.
    source_note_id: Option<String>,
    /// Subtasks to create under this new task, in order.
    #[validate(max_items = 30)]
    subtasks: Option<Vec<SubtaskDraft>>,
) -> laravel::Result<Value> {
    let Some((user, viewer)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({
            "error": "temporary_mode_read_only",
            "message": "Write proposals require a saved conversation thread."
        }));
    }

    let trimmed_title = title.as_deref().map(str::trim).unwrap_or("").to_owned();
    let priority = match given_choice("priority", priority.as_deref(), PRIORITIES) {
        Ok(priority) => priority,
        Err(unknown) => return Ok(unknown),
    };
    let mut warnings = Vec::new();
    if trimmed_title.is_empty() {
        warnings.push(warning("missing_required", true, "title", None));
    }

    let (resolved_owner_id, resolved_owner_name) =
        match given_owner(owner_id.as_deref(), owner_name.as_deref(), &mut warnings).await? {
            Ok(owner) => owner.unwrap_or_default(),
            Err(unknown) => return Ok(unknown),
        };

    let parsed_due = match given_date(due_date.as_deref()) {
        Ok(date) => date.map(|date| date.to_string()),
        Err(unreadable) => return Ok(unreadable),
    };
    if let (Some(date_str), Some(source)) = (
        parsed_due.as_ref(),
        due_date_source.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    ) {
        warnings.push(AssistantProposalWarning {
            code: "resolved_date".to_owned(),
            blocking: false,
            field: Some("due_date".to_owned()),
            resolved_value: Some(date_str.clone()),
            source_text: Some(source.to_owned()),
            candidates: Vec::new(),
            duplicates: Vec::new(),
        });
    }

    if !trimmed_title.is_empty() {
        let duplicates = find_duplicate_tasks(viewer, &trimmed_title).await?;
        if !duplicates.is_empty() {
            warnings.push(AssistantProposalWarning {
                code: "possible_duplicate".to_owned(),
                blocking: false,
                field: Some("title".to_owned()),
                resolved_value: None,
                source_text: None,
                candidates: Vec::new(),
                duplicates,
            });
        }
    }

    let committee = match given_committee(&user, committee_id.as_deref()).await? {
        Ok(committee) => committee,
        Err(unknown) => return Ok(unknown),
    };
    let source_note = match given_source_note(&user, source_note_id.as_deref()).await? {
        Ok(note) => note,
        Err(refused) => return Ok(refused),
    };
    let subtasks = match resolve_subtasks(subtasks.unwrap_or_default()).await? {
        Ok(rows) => rows,
        Err(unsettled) => return Ok(unsettled),
    };

    let payload = json!({
        "title": trimmed_title,
        "description": description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        "owner_id": resolved_owner_id,
        "owner_name": resolved_owner_name,
        "due_date": parsed_due,
        "priority": priority,
        "committee_id": committee.as_ref().map(|committee| committee.id),
        "committee_name": committee.as_ref().map(|committee| &committee.name),
        "source_note_id": source_note.as_ref().map(|note| note.id),
        "source_note_title": source_note.as_ref().map(|note| &note.title),
        "subtasks": subtasks,
    });

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::CreateTask,
            target_entity_type: None,
            target_entity_id: None,
            expected_revision: None,
            before_snapshot: json!({}),
            payload,
            warnings: warnings.clone(),
        },
    );
    record_activity(&agent.collector, "tasks", Vec::new());

    Ok(json!({
        "proposed": true,
        "kind": "create_task",
        "warning_codes": warnings.iter().map(|w| w.code.as_str()).collect::<Vec<_>>(),
    }))
}

/// 2. Stage an Action Proposal Card to update an existing task. Only pass the fields the user asked to change.
/// Nothing is saved until the user taps Apply.
#[ai::tool(name = "propose_update_task", sequential)]
#[allow(clippy::too_many_arguments)]
pub async fn propose_update_task(
    agent: &ExecutiveAssistantAgent,
    /// Task UUID.
    task_id: String,
    /// New title if changing.
    title: Option<String>,
    /// New description if changing.
    description: Option<String>,
    /// New assignee name if changing.
    owner_name: Option<String>,
    /// New assignee UUID if changing.
    owner_id: Option<String>,
    /// New due date as YYYY-MM-DD if changing.
    due_date: Option<String>,
    /// Original relative date phrase if resolved.
    due_date_source: Option<String>,
    /// New priority (low, medium, high, urgent) if changing.
    priority: Option<String>,
    /// New open status (inbox, next_action, waiting_on, someday) if changing.
    status: Option<String>,
    /// New committee UUID if changing.
    committee_id: Option<String>,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({ "error": "temporary_mode_read_only" }));
    }
    let Some(id) = parse_uuid(Some(&task_id)) else {
        return Ok(json!({ "error": "not_found" }));
    };
    let Some(task) = Task::find(id).await? else {
        return Ok(json!({ "error": "not_found" }));
    };
    if task.deleted_at.is_some() || !user.can(TaskPolicy::view, &task).await? {
        return Ok(json!({ "error": "not_found" }));
    }
    if !user.can(TaskPolicy::update, &task).await? {
        return Ok(permission_denied("Only the task's creator can change it."));
    }
    if task.status.is_finished() {
        return Ok(json!({
            "error": "task_is_finished",
            "message": "Nothing was staged. The task is already completed or closed, so it has to be reopened first."
        }));
    }

    let current_owner_name = match task.owner_id {
        Some(pid) => Person::find(pid).await?.map(|p| p.name().to_owned()),
        None => None,
    };
    let current_committee_name = match task.committee_id {
        Some(cid) => Committee::find(cid).await?.map(|c| c.name),
        None => None,
    };

    let mut warnings = Vec::new();
    let mut changes = serde_json::Map::new();

    for (field, raw) in [("title", title.as_deref()), ("description", description.as_deref())] {
        if let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) {
            changes.insert(field.to_owned(), json!(text));
        }
    }
    match given_owner(owner_id.as_deref(), owner_name.as_deref(), &mut warnings).await? {
        Ok(Some((resolved_id, resolved_name))) => {
            changes.insert("owner_id".to_owned(), json!(resolved_id));
            changes.insert("owner_name".to_owned(), json!(resolved_name));
        }
        Ok(None) => {}
        Err(unknown) => return Ok(unknown),
    }
    let parsed_due = match given_date(due_date.as_deref()) {
        Ok(date) => date.map(|date| date.to_string()),
        Err(unreadable) => return Ok(unreadable),
    };
    if let Some(parsed_due) = parsed_due {
        if let Some(source) = due_date_source.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            warnings.push(AssistantProposalWarning {
                code: "resolved_date".to_owned(),
                blocking: false,
                field: Some("due_date".to_owned()),
                resolved_value: Some(parsed_due.clone()),
                source_text: Some(source.to_owned()),
                candidates: Vec::new(),
                duplicates: Vec::new(),
            });
        }
        changes.insert("due_date".to_owned(), json!(parsed_due));
    }
    for (field, raw, allowed) in [
        ("priority", priority.as_deref(), PRIORITIES),
        ("status", status.as_deref(), OPEN_STATUSES),
    ] {
        match given_choice(field, raw, allowed) {
            Ok(Some(choice)) => {
                changes.insert(field.to_owned(), json!(choice));
            }
            Ok(None) => {}
            Err(unknown) => return Ok(unknown),
        }
    }
    // The committee it is already in is no change, even an archived one.
    let current_committee = task.committee_id.map(|id| id.to_string());
    let committee_id = committee_id.filter(|id| Some(id.trim().to_ascii_lowercase()) != current_committee);
    match given_committee(&user, committee_id.as_deref()).await? {
        Ok(Some(committee)) => {
            changes.insert("committee_id".to_owned(), json!(committee.id));
            changes.insert("committee_name".to_owned(), json!(committee.name));
        }
        Ok(None) => {}
        Err(unknown) => return Ok(unknown),
    }

    if changes.is_empty() {
        return Ok(nothing_to_change());
    }

    let before_snapshot = json!({
        "title": task.title,
        "description": task.description,
        "owner_id": task.owner_id,
        "owner_name": current_owner_name,
        "due_date": task.due_date.map(|d| d.to_string()),
        "priority": task.priority,
        "status": task.status,
        "committee_id": task.committee_id,
        "committee_name": current_committee_name,
    });

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::UpdateTask,
            target_entity_type: Some("task".to_owned()),
            target_entity_id: Some(task.id),
            expected_revision: Some(task.revision),
            before_snapshot,
            payload: Value::Object(changes),
            warnings: warnings.clone(),
        },
    );
    record_activity(
        &agent.collector,
        "tasks",
        vec![cited("task", task.id, task.committee_id, &task.title)],
    );

    Ok(json!({
        "proposed": true,
        "kind": "update_task",
        "task_id": task.id,
        "warning_codes": warnings.iter().map(|w| w.code.as_str()).collect::<Vec<_>>(),
    }))
}

/// 3. Stage an Action Proposal Card to mark an existing task as completed. Nothing is saved until the user taps Apply.
#[ai::tool(name = "propose_complete_task", sequential)]
pub async fn propose_complete_task(
    agent: &ExecutiveAssistantAgent,
    /// Task UUID to mark completed.
    task_id: String,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({ "error": "temporary_mode_read_only" }));
    }
    let Some(id) = parse_uuid(Some(&task_id)) else {
        return Ok(json!({ "error": "not_found" }));
    };
    let Some(task) = Task::find(id).await? else {
        return Ok(json!({ "error": "not_found" }));
    };
    if task.deleted_at.is_some() || !user.can(TaskPolicy::view, &task).await? {
        return Ok(json!({ "error": "not_found" }));
    }
    if !user.can(TaskPolicy::work, &task).await? {
        return Ok(permission_denied(
            "The user may only change the subtasks assigned to them.",
        ));
    }
    if task.status.is_finished() {
        return Ok(json!({
            "error": "task_is_finished",
            "message": "Nothing was staged. The task is already completed or closed."
        }));
    }

    // They are completed with it, so the card says how many there are.
    let open_subtasks = tasks::open_subtasks(&task).count().await?;

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::CompleteTask,
            target_entity_type: Some("task".to_owned()),
            target_entity_id: Some(task.id),
            expected_revision: Some(task.revision),
            before_snapshot: json!({
                "title": task.title,
                "status": task.status,
                "open_subtasks": open_subtasks,
            }),
            payload: json!({
                "status": "completed",
            }),
            warnings: Vec::new(),
        },
    );
    record_activity(
        &agent.collector,
        "tasks",
        vec![cited("task", task.id, task.committee_id, &task.title)],
    );

    Ok(json!({ "proposed": true, "kind": "complete_task", "task_id": task.id, "open_subtasks": open_subtasks }))
}

/// 4. Stage an Action Proposal Card to reopen a completed task. Nothing is saved until the user taps Apply.
#[ai::tool(name = "propose_reopen_task", sequential)]
pub async fn propose_reopen_task(
    agent: &ExecutiveAssistantAgent,
    /// Task UUID to reopen.
    task_id: String,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({ "error": "temporary_mode_read_only" }));
    }
    let Some(id) = parse_uuid(Some(&task_id)) else {
        return Ok(json!({ "error": "not_found" }));
    };
    let Some(task) = Task::find(id).await? else {
        return Ok(json!({ "error": "not_found" }));
    };
    if task.deleted_at.is_some() || !user.can(TaskPolicy::view, &task).await? {
        return Ok(json!({ "error": "not_found" }));
    }
    if !user.can(TaskPolicy::work, &task).await? {
        return Ok(permission_denied(
            "The user may only change the subtasks assigned to them.",
        ));
    }
    if !task.status.is_finished() {
        return Ok(json!({ "error": "task_is_open", "message": "Nothing was staged. The task is already open." }));
    }

    if task.status == TaskStatus::Closed {
        return Ok(json!({
            "error": "task_is_closed",
            "message": "Nothing was staged. The task was closed, not completed. Tell the user to open it and reopen it there.",
        }));
    }

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::ReopenTask,
            target_entity_type: Some("task".to_owned()),
            target_entity_id: Some(task.id),
            expected_revision: Some(task.revision),
            before_snapshot: json!({
                "title": task.title,
                "status": task.status,
            }),
            payload: json!({
                "status": "next_action",
            }),
            warnings: Vec::new(),
        },
    );
    record_activity(
        &agent.collector,
        "tasks",
        vec![cited("task", task.id, task.committee_id, &task.title)],
    );

    Ok(json!({ "proposed": true, "kind": "reopen_task", "task_id": task.id }))
}

/// 5. Stage an Action Proposal Card to draft a new note. Nothing is saved until the user taps Apply.
#[ai::tool(name = "propose_draft_note", sequential)]
pub async fn propose_draft_note(
    agent: &ExecutiveAssistantAgent,
    /// Note title.
    title: Option<String>,
    /// Markdown note content.
    content: Option<String>,
    /// Optional note type: board_meeting, executive_meeting, sector_meeting, one_on_one, personal, other.
    note_type: Option<String>,
    /// Optional note date as YYYY-MM-DD (defaults to today).
    note_date: Option<String>,
    /// Optional committee UUID.
    committee_id: Option<String>,
) -> laravel::Result<Value> {
    let Some((user, viewer)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({ "error": "temporary_mode_read_only" }));
    }

    let note_type = match given_choice("note_type", note_type.as_deref(), NOTE_TYPES) {
        Ok(note_type) => note_type,
        Err(unknown) => return Ok(unknown),
    };
    let trimmed_title = title.as_deref().map(str::trim).unwrap_or("").to_owned();
    let mut warnings = Vec::new();
    if trimmed_title.is_empty() {
        warnings.push(warning("missing_required", true, "title", None));
    } else {
        let duplicates = find_duplicate_notes(viewer, &trimmed_title).await?;
        if !duplicates.is_empty() {
            warnings.push(AssistantProposalWarning {
                code: "possible_duplicate".to_owned(),
                blocking: false,
                field: Some("title".to_owned()),
                resolved_value: None,
                source_text: None,
                candidates: Vec::new(),
                duplicates,
            });
        }
    }

    let resolved_date = match given_date(note_date.as_deref()) {
        Ok(Some(date)) => date.to_string(),
        Ok(None) => today()?.to_string(),
        Err(unreadable) => return Ok(unreadable),
    };
    let committee = match given_committee(&user, committee_id.as_deref()).await? {
        Ok(committee) => committee,
        Err(unknown) => return Ok(unknown),
    };

    let payload = json!({
        "title": trimmed_title,
        "content": content.as_deref().map(str::trim).unwrap_or(""),
        "note_type": note_type,
        "note_date": resolved_date,
        "committee_id": committee.as_ref().map(|committee| committee.id),
        "committee_name": committee.as_ref().map(|committee| &committee.name),
    });

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::DraftNote,
            target_entity_type: None,
            target_entity_id: None,
            expected_revision: None,
            before_snapshot: json!({}),
            payload,
            warnings: warnings.clone(),
        },
    );
    record_activity(&agent.collector, "notes", Vec::new());

    Ok(json!({
        "proposed": true,
        "kind": "draft_note",
        "warning_codes": warnings.iter().map(|w| w.code.as_str()).collect::<Vec<_>>(),
    }))
}

/// 6. Stage an Action Proposal Card to update or append to an existing note. Shows before/after preview.
/// Nothing is saved until the user taps Apply.
#[ai::tool(name = "propose_update_note", sequential)]
pub async fn propose_update_note(
    agent: &ExecutiveAssistantAgent,
    /// Note UUID.
    note_id: String,
    /// How to apply content: 'append' (default) or 'replace'.
    mode: Option<String>,
    /// Optional new title.
    title: Option<String>,
    /// Content to append or replace with.
    content: Option<String>,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({ "error": "temporary_mode_read_only" }));
    }
    let Some(id) = parse_uuid(Some(&note_id)) else {
        return Ok(json!({ "error": "not_found" }));
    };
    let Some(note) = Note::find(id).await? else {
        return Ok(json!({ "error": "not_found" }));
    };
    if note.deleted_at.is_some() || !user.can(NotePolicy::view, &note).await? {
        return Ok(json!({ "error": "not_found" }));
    }

    let mode_str = match mode.as_deref().map(str::trim) {
        Some("replace") => "replace",
        _ => "append",
    };

    let existing_content = note.content.clone().unwrap_or_default();
    let next_content = match content.as_deref().map(str::trim) {
        Some(text) if !text.is_empty() => {
            if mode_str == "replace" || existing_content.trim().is_empty() {
                text.to_owned()
            } else {
                format!("{}\n\n{}", existing_content.trim_end(), text)
            }
        }
        _ => existing_content.clone(),
    };
    let next_title = title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty() && *title != note.title);
    if next_title.is_none() && next_content == existing_content {
        return Ok(nothing_to_change());
    }
    // Whoever reads a note may write in it; its title is its creator's.
    if next_title.is_some() && !user.can(NotePolicy::update, &note).await? {
        return Ok(permission_denied(
            "Only the note's creator can rename it. Its text can still be changed: leave the title out.",
        ));
    }

    let mut changes = json!({ "mode": mode_str });
    if let Some(next_title) = next_title {
        changes["title"] = json!(next_title);
    }
    if next_content != existing_content {
        changes["content"] = json!(next_content);
    }

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::UpdateNote,
            target_entity_type: Some("note".to_owned()),
            target_entity_id: Some(note.id),
            expected_revision: Some(note.revision),
            before_snapshot: json!({
                "title": note.title,
                "content": existing_content,
            }),
            payload: changes,
            warnings: Vec::new(),
        },
    );
    record_activity(
        &agent.collector,
        "notes",
        vec![cited("note", note.id, note.committee_id, &note.title)],
    );

    Ok(json!({ "proposed": true, "kind": "update_note", "note_id": note.id }))
}

/// 7. Stage an Action Proposal Card to add a new reading to an existing KPI. Nothing is saved until the user taps Apply.
#[ai::tool(name = "propose_add_kpi_reading", sequential)]
pub async fn propose_add_kpi_reading(
    agent: &ExecutiveAssistantAgent,
    /// KPI UUID.
    kpi_id: String,
    /// Numeric reading value as string, e.g. '17.4' or '52'.
    value: Option<String>,
    /// Reading date as YYYY-MM-DD (defaults to today).
    reading_date: Option<String>,
    /// Original relative date phrase if resolved.
    reading_date_source: Option<String>,
    /// Optional note explaining the reading.
    note: Option<String>,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({ "error": "temporary_mode_read_only" }));
    }
    let Some(id) = parse_uuid(Some(&kpi_id)) else {
        return Ok(json!({ "error": "not_found" }));
    };
    let Some(kpi) = Kpi::find(id).await? else {
        return Ok(json!({ "error": "not_found" }));
    };
    if kpi.deleted_at.is_some() || !user.can(KpiPolicy::view, &kpi).await? {
        return Ok(json!({ "error": "not_found" }));
    }
    if !user.can(KpiPolicy::record_reading, &kpi).await? {
        return Ok(permission_denied("The user may not record readings on this KPI."));
    }

    let mut warnings = Vec::new();
    let trimmed_value = value.as_deref().map(str::trim).unwrap_or("").to_owned();
    if kpis::target_amount(&trimmed_value).is_none() {
        warnings.push(warning("missing_required", true, "value", None));
    }

    // Today only when no date was given: one that cannot be read is asked for, never guessed.
    let parsed_date = match reading_date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(given) => parse_date(Some(given)),
        None => Some(today()?),
    };
    if parsed_date.is_none() {
        warnings.push(warning("missing_required", true, "reading_date", None));
    }
    if let (Some(date), Some(source)) = (
        parsed_date,
        reading_date_source.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    ) {
        warnings.push(AssistantProposalWarning {
            code: "resolved_date".to_owned(),
            blocking: false,
            field: Some("reading_date".to_owned()),
            resolved_value: Some(date.to_string()),
            source_text: Some(source.to_owned()),
            candidates: Vec::new(),
            duplicates: Vec::new(),
        });
    }

    let existing_on_date = match parsed_date {
        Some(date) => {
            KpiReading::query()
                .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::reading_date.eq(date) & KpiReading::live())
                .first()
                .await?
        }
        None => None,
    };
    if let Some(ref existing) = existing_on_date {
        warnings.push(AssistantProposalWarning {
            code: "duplicate_reading_date".to_owned(),
            blocking: false,
            field: Some("reading_date".to_owned()),
            resolved_value: Some(existing.value.to_string()),
            source_text: Some(existing.reading_date.to_string()),
            candidates: Vec::new(),
            duplicates: Vec::new(),
        });
    }

    let latest = kpis::open_record(&user, Some(kpi.id)).await?;
    let current_value = latest.as_ref().and_then(|d| d.row.meta.current).map(|v| v.to_string());

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::AddKpiReading,
            target_entity_type: Some("kpi".to_owned()),
            target_entity_id: Some(kpi.id),
            expected_revision: existing_on_date.as_ref().map(|r| r.revision),
            before_snapshot: json!({
                "kpi_name": kpi.name,
                "unit": kpi.unit,
                "current_value": current_value,
                "existing_date_value": existing_on_date.as_ref().map(|r| r.value.to_string()),
            }),
            payload: json!({
                "kpi_id": kpi.id,
                "kpi_name": kpi.name,
                "unit": kpi.unit,
                "value": trimmed_value,
                "reading_date": parsed_date.map(|date| date.to_string()),
                "note": note.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            }),
            warnings: warnings.clone(),
        },
    );
    record_activity(&agent.collector, "kpis", vec![cited("kpi", kpi.id, None, &kpi.name)]);

    Ok(json!({
        "proposed": true,
        "kind": "add_kpi_reading",
        "kpi_id": kpi.id,
        "warning_codes": warnings.iter().map(|w| w.code.as_str()).collect::<Vec<_>>(),
    }))
}

/// 8. Stage an Action Proposal Card to add a comment to a task, KPI, or person. Nothing is saved until the user taps Apply.
#[ai::tool(name = "propose_add_comment", sequential)]
pub async fn propose_add_comment(
    agent: &ExecutiveAssistantAgent,
    /// Target entity type: task, kpi, or person.
    entity_type: String,
    /// Target record UUID.
    entity_id: String,
    /// Comment text.
    body: Option<String>,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({ "error": "temporary_mode_read_only" }));
    }
    let Some(id) = parse_uuid(Some(&entity_id)) else {
        return Ok(json!({ "error": "not_found" }));
    };

    let (canonical_type, target_title, committee_id) = match entity_type.trim() {
        "task" => {
            let Some(task) = Task::find(id).await? else {
                return Ok(json!({ "error": "not_found" }));
            };
            if task.deleted_at.is_some() || !user.can(TaskPolicy::view, &task).await? {
                return Ok(json!({ "error": "not_found" }));
            }
            if !user.can(TaskPolicy::comment, &task).await? {
                return Ok(permission_denied("The user may only comment on tasks of their own."));
            }
            ("task", task.title, task.committee_id)
        }
        "kpi" => {
            let Some(kpi) = Kpi::find(id).await? else {
                return Ok(json!({ "error": "not_found" }));
            };
            if kpi.deleted_at.is_some() || !user.can(KpiPolicy::view, &kpi).await? {
                return Ok(json!({ "error": "not_found" }));
            }
            if !user.can(KpiPolicy::comment, &kpi).await? {
                return Ok(permission_denied("The user may not comment on this KPI."));
            }
            ("kpi", kpi.name, None)
        }
        "person" => {
            let Some(person) = Person::find(id).await? else {
                return Ok(json!({ "error": "not_found" }));
            };
            if person.deleted_at.is_some() || !user.can(PersonPolicy::view, &person).await? {
                return Ok(json!({ "error": "not_found" }));
            }
            if !user.can(PersonPolicy::comment, &person).await? {
                return Ok(permission_denied("The user may not comment on this person."));
            }
            ("person", person.name().to_owned(), None)
        }
        _ => return Ok(json!({ "error": "unsupported_entity_type" })),
    };

    let trimmed_body = body.as_deref().map(str::trim).unwrap_or("").to_owned();
    let mut warnings = Vec::new();
    if trimmed_body.is_empty() {
        warnings.push(warning("missing_required", true, "body", None));
    }

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::AddComment,
            target_entity_type: Some(canonical_type.to_owned()),
            target_entity_id: Some(id),
            expected_revision: None,
            before_snapshot: json!({ "target_title": target_title }),
            payload: json!({
                "entity_type": canonical_type,
                "entity_id": id,
                "body": trimmed_body,
            }),
            warnings: warnings.clone(),
        },
    );

    let area = match canonical_type {
        "task" => "tasks",
        "kpi" => "kpis",
        _ => "people",
    };
    record_activity(
        &agent.collector,
        area,
        vec![cited(canonical_type, id, committee_id, &target_title)],
    );

    Ok(json!({
        "proposed": true,
        "kind": "add_comment",
        "entity_type": canonical_type,
        "entity_id": id,
    }))
}

/// 9. Stage an Action Proposal Card to add one subtask to an existing task. Call it once per subtask.
/// Nothing is saved until the user taps Apply.
#[ai::tool(name = "propose_create_subtask", sequential)]
#[allow(clippy::too_many_arguments)]
pub async fn propose_create_subtask(
    agent: &ExecutiveAssistantAgent,
    /// UUID of the task the subtask goes under. It must be a top-level task, not a subtask.
    parent_task_id: String,
    /// Subtask title.
    title: Option<String>,
    /// Optional subtask description.
    description: Option<String>,
    /// Assignee full or partial name when mentioned by user.
    owner_name: Option<String>,
    /// Assignee person UUID if already known.
    owner_id: Option<String>,
    /// Due date as YYYY-MM-DD.
    due_date: Option<String>,
    /// Original relative date phrase from user if resolved.
    due_date_source: Option<String>,
    /// Optional priority: low, medium, high, urgent.
    priority: Option<String>,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({ "error": "temporary_mode_read_only" }));
    }
    let Some(id) = parse_uuid(Some(&parent_task_id)) else {
        return Ok(json!({ "error": "not_found" }));
    };
    let Some(parent) = Task::find(id).await? else {
        return Ok(json!({ "error": "not_found" }));
    };
    if parent.deleted_at.is_some() || !user.can(TaskPolicy::view, &parent).await? {
        return Ok(json!({ "error": "not_found" }));
    }
    if !user.can(TaskPolicy::work, &parent).await? {
        return Ok(json!({ "error": "permission_denied" }));
    }
    if parent.parent_id.is_some() {
        return Ok(json!({
            "error": "parent_is_a_subtask",
            "message": "A subtask cannot have subtasks of its own."
        }));
    }
    if parent.status.is_finished() {
        return Ok(json!({
            "error": "parent_is_finished",
            "message": "The task is completed or closed. It has to be reopened first."
        }));
    }

    let title = title.as_deref().map(str::trim).unwrap_or("").to_owned();
    let priority = match given_choice("priority", priority.as_deref(), PRIORITIES) {
        Ok(priority) => priority,
        Err(unknown) => return Ok(unknown),
    };
    let mut warnings = Vec::new();
    if title.is_empty() {
        warnings.push(warning("missing_required", true, "title", None));
    } else {
        let needle = normalize(&title);
        let duplicates: Vec<ProposalDuplicateRef> = Task::query()
            .filter(Task::parent_id.eq(parent.id) & Task::live())
            .get()
            .await?
            .into_iter()
            .filter(|sibling| normalize(&sibling.title) == needle)
            .take(3)
            .map(|sibling| ProposalDuplicateRef {
                entity_type: "task".to_owned(),
                id: sibling.id,
                title: String::new(),
            })
            .collect();
        if !duplicates.is_empty() {
            warnings.push(AssistantProposalWarning {
                duplicates,
                ..warning("possible_duplicate", false, "title", None)
            });
        }
    }

    let (owner_id, owner_name) = match given_owner(owner_id.as_deref(), owner_name.as_deref(), &mut warnings).await? {
        Ok(owner) => owner.unwrap_or_default(),
        Err(unknown) => return Ok(unknown),
    };
    let due_date = match given_date(due_date.as_deref()) {
        Ok(date) => date.map(|date| date.to_string()),
        Err(unreadable) => return Ok(unreadable),
    };
    if let (Some(date), Some(source)) = (
        due_date.as_ref(),
        due_date_source.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    ) {
        warnings.push(AssistantProposalWarning {
            resolved_value: Some(date.clone()),
            ..warning("resolved_date", false, "due_date", Some(source))
        });
    }

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::CreateSubtask,
            target_entity_type: Some("task".to_owned()),
            target_entity_id: Some(parent.id),
            expected_revision: None,
            before_snapshot: json!({}),
            payload: json!({
                "title": title,
                "description": description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                "owner_id": owner_id,
                "owner_name": owner_name,
                "due_date": due_date,
                "priority": priority,
            }),
            warnings: warnings.clone(),
        },
    );
    record_activity(
        &agent.collector,
        "tasks",
        vec![cited("task", parent.id, parent.committee_id, &parent.title)],
    );

    Ok(json!({
        "proposed": true,
        "kind": "create_subtask",
        "parent_task_id": parent.id,
        "warning_codes": warnings.iter().map(|w| w.code.as_str()).collect::<Vec<_>>(),
    }))
}

/// 10. Stage an Action Proposal Card to give an existing KPI to another owner. Call it once per KPI.
/// Nothing is saved until the user taps Apply.
#[ai::tool(name = "propose_update_kpi_owner", sequential)]
pub async fn propose_update_kpi_owner(
    agent: &ExecutiveAssistantAgent,
    /// KPI UUID.
    kpi_id: String,
    /// New owner full or partial name.
    owner_name: Option<String>,
    /// New owner person UUID if already known.
    owner_id: Option<String>,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({ "error": "temporary_mode_read_only" }));
    }
    let Some(id) = parse_uuid(Some(&kpi_id)) else {
        return Ok(json!({ "error": "not_found" }));
    };
    let Some(kpi) = Kpi::find(id).await? else {
        return Ok(json!({ "error": "not_found" }));
    };
    if kpi.deleted_at.is_some() || !user.can(KpiPolicy::view, &kpi).await? {
        return Ok(json!({ "error": "not_found" }));
    }
    if !user.can(KpiPolicy::update, &kpi).await? {
        return Ok(json!({
            "error": "permission_denied",
            "message": "Only the KPI's creator or someone who sees the whole workspace can change its owner."
        }));
    }

    let mut warnings = Vec::new();
    let (next_id, next_name) = match given_owner(owner_id.as_deref(), owner_name.as_deref(), &mut warnings).await? {
        Ok(owner) => owner.unwrap_or_default(),
        Err(unknown) => return Ok(unknown),
    };
    if next_id.is_some() && next_id == kpi.owner_id {
        return Ok(json!({ "unchanged": true, "message": "This person already owns the KPI." }));
    }
    if next_id.is_none() && warnings.is_empty() {
        warnings.push(warning("missing_required", true, "owner_id", None));
    }

    let current_name = match kpi.owner_id {
        Some(pid) => Person::find(pid).await?.map(|p| p.name().to_owned()),
        None => None,
    };

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::UpdateKpiOwner,
            target_entity_type: Some("kpi".to_owned()),
            target_entity_id: Some(kpi.id),
            expected_revision: Some(kpi.revision),
            before_snapshot: json!({ "owner_id": kpi.owner_id, "owner_name": current_name }),
            payload: json!({ "owner_id": next_id, "owner_name": next_name }),
            warnings: warnings.clone(),
        },
    );
    record_activity(&agent.collector, "kpis", vec![cited("kpi", kpi.id, None, &kpi.name)]);

    Ok(json!({
        "proposed": true,
        "kind": "update_kpi_owner",
        "kpi_id": kpi.id,
        "warning_codes": warnings.iter().map(|w| w.code.as_str()).collect::<Vec<_>>(),
    }))
}

/// 11. Stage an Action Proposal Card to set one KPI's targets for exact periods. Read the KPI with kpis_get first:
/// its `frequency` decides what a period is. Never guess a year or a period: ask the user. Nothing is saved until
/// the user taps Apply.
#[ai::tool(name = "propose_set_kpi_targets", sequential)]
pub async fn propose_set_kpi_targets(
    agent: &ExecutiveAssistantAgent,
    /// KPI UUID.
    kpi_id: String,
    /// The targets, one per period. Only the periods the user asked for.
    #[validate(min_items = 1, max_items = 40)]
    targets: Vec<PeriodTargetDraft>,
    /// The user's own words for the period when you resolved them, e.g. 'الربع القادم'.
    period_source: Option<String>,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(json!({ "error": "unauthorized" }));
    };
    if agent.temporary_mode {
        return Ok(json!({ "error": "temporary_mode_read_only" }));
    }
    let Some(id) = parse_uuid(Some(&kpi_id)) else {
        return Ok(json!({ "error": "not_found" }));
    };
    let Some(kpi) = Kpi::find(id).await? else {
        return Ok(json!({ "error": "not_found" }));
    };
    if kpi.deleted_at.is_some() || !user.can(KpiPolicy::view, &kpi).await? {
        return Ok(json!({ "error": "not_found" }));
    }
    if !user.can(KpiPolicy::set_targets, &kpi).await? {
        return Ok(json!({
            "error": "permission_denied",
            "message": "Only the KPI's creator or an administrator can set its targets."
        }));
    }

    let current_period = Period::of(today()?, kpi.frequency);
    let held = KpiTarget::query()
        .filter(KpiTarget::kpi_id.eq(kpi.id) & KpiTarget::live())
        .get()
        .await?;
    let mut named = HashSet::new();
    let mut before = Vec::new();
    let mut rows = Vec::new();

    for draft in &targets {
        // ASST-W08: a period in another cadence's form is refused, never converted.
        let Some(period) = Period::parse(&draft.period, kpi.frequency) else {
            return Ok(json!({
                "error": "period_outside_cadence",
                "period": draft.period,
                "frequency": kpi.frequency,
                "example": current_period.code(kpi.frequency),
                "message": "Nothing was staged. This KPI has no such period. Ask the user which of its periods they mean; do not convert it yourself.",
            }));
        };
        let code = period.code(kpi.frequency);
        if !named.insert(code.clone()) {
            return Ok(json!({ "error": "repeated_period", "period": code }));
        }
        let Some(value) = kpis::target_amount(&draft.value) else {
            return Ok(json!({ "error": "invalid_value", "period": code, "value": draft.value }));
        };
        let current = held
            .iter()
            .find(|target| target.year == period.year && target.period == period.period)
            .map(|target| &target.target_value);
        if current == Some(&value) {
            continue;
        }

        before.push(json!({ "key": code, "target_value": current.map(|held| held.to_string()) }));
        rows.push(json!({
            "key": code,
            "year": period.year,
            "period": period.period,
            "ended": period.index(kpi.frequency) < current_period.index(kpi.frequency),
            "target_value": draft.value.trim(),
        }));
    }

    if rows.is_empty() {
        return Ok(json!({ "unchanged": true, "message": "These periods already have these targets." }));
    }

    let staged: Vec<Value> = rows.iter().map(|row| row["key"].clone()).collect();
    let warnings: Vec<AssistantProposalWarning> = period_source
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|source| warning("resolved_period", false, "targets", Some(source)))
        .into_iter()
        .collect();

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::SetKpiTargets,
            target_entity_type: Some("kpi".to_owned()),
            target_entity_id: Some(kpi.id),
            expected_revision: None,
            before_snapshot: json!({ "targets": before }),
            payload: json!({ "unit": kpi.unit, "frequency": kpi.frequency, "targets": rows }),
            warnings,
        },
    );
    record_activity(&agent.collector, "kpis", vec![cited("kpi", kpi.id, None, &kpi.name)]);

    Ok(json!({ "proposed": true, "kind": "set_kpi_targets", "kpi_id": kpi.id, "periods": staged }))
}
