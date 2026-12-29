use laravel::ai;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use serde_json::{Value, json};

use crate::actions::kpis;
use crate::ai::agents::ExecutiveAssistantAgent;
use crate::ai::tools::assistant::{DraftProposal, live_caller, record_activity, record_draft_proposal};
use crate::models::{
    AssistantCitationRef, AssistantProposalKind, AssistantProposalWarning, Committee, CommitteePolicy, Kpi, KpiPolicy,
    KpiReading, Note, NotePolicy, Person, PersonPolicy, ProposalCandidate, ProposalDuplicateRef, Task, TaskPolicy,
    TaskPriority, TaskStatus, User, ViewerScope,
};
use crate::support::search::normalize;
use crate::support::tasks::today;

fn parse_uuid(raw: Option<&str>) -> Option<Uuid> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| Uuid::parse_str(s).ok())
}

fn parse_date(raw: Option<&str>) -> Option<Date> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| s.parse::<Date>().ok())
}

fn normalize_priority(raw: Option<&str>) -> Option<&'static str> {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("low") => Some("low"),
        Some("medium") => Some("medium"),
        Some("high") => Some("high"),
        Some("urgent") => Some("urgent"),
        _ => None,
    }
}

fn normalize_task_status(raw: Option<&str>) -> Option<&'static str> {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("inbox") => Some("inbox"),
        Some("next_action") => Some("next_action"),
        Some("waiting_on") => Some("waiting_on"),
        Some("someday") => Some("someday"),
        _ => None,
    }
}

fn normalize_note_type(raw: Option<&str>) -> Option<&'static str> {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("board_meeting") => Some("board_meeting"),
        Some("executive_meeting") => Some("executive_meeting"),
        Some("sector_meeting") => Some("sector_meeting"),
        Some("one_on_one") => Some("one_on_one"),
        Some("personal") => Some("personal"),
        Some("other") => Some("other"),
        _ => None,
    }
}

fn priority_label(priority: Option<TaskPriority>) -> Option<&'static str> {
    match priority {
        Some(TaskPriority::Low) => Some("low"),
        Some(TaskPriority::Medium) => Some("medium"),
        Some(TaskPriority::High) => Some("high"),
        Some(TaskPriority::Urgent) => Some("urgent"),
        None => None,
    }
}

fn status_label(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Inbox => "inbox",
        TaskStatus::NextAction => "next_action",
        TaskStatus::WaitingOn => "waiting_on",
        TaskStatus::Someday => "someday",
        TaskStatus::Completed => "completed",
        TaskStatus::Closed => "closed",
    }
}

fn cited(entity_type: &str, id: Uuid, committee_id: Option<Uuid>, title: impl Into<String>) -> AssistantCitationRef {
    AssistantCitationRef {
        entity_type: entity_type.to_owned(),
        id,
        committee_id,
        title: title.into(),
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

/// Resolve an owner by explicit ID or name, flagging ambiguous or unmatched names (`ASST-W03`).
async fn resolve_owner(
    owner_id: Option<Uuid>,
    owner_name: Option<&str>,
    warnings: &mut Vec<AssistantProposalWarning>,
) -> laravel::Result<(Option<Uuid>, Option<String>)> {
    if let Some(id) = owner_id
        && let Some(person) = Person::query()
            .filter(Person::id.eq(id) & Person::assignable())
            .first()
            .await?
    {
        return Ok((Some(person.id), Some(person_display(&person))));
    }

    let Some(raw_name) = owner_name.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok((None, None));
    };

    let needle = normalize(raw_name);
    let people = Person::query()
        .filter(Person::assignable())
        .order_by(Person::full_name.asc())
        .limit(200)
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

    match matched.len() {
        1 => {
            let p = matched[0];
            Ok((Some(p.id), Some(person_display(p))))
        }
        n if n > 1 => {
            let candidates = matched
                .into_iter()
                .take(8)
                .map(|p| ProposalCandidate {
                    id: p.id,
                    label: person_display(p),
                    subtitle: p.role_title.clone().or_else(|| p.organization.clone()),
                })
                .collect();
            warnings.push(AssistantProposalWarning {
                code: "ambiguous_owner".to_owned(),
                blocking: true,
                field: Some("owner_id".to_owned()),
                resolved_value: None,
                source_text: Some(raw_name.to_owned()),
                candidates,
                duplicates: Vec::new(),
            });
            Ok((None, Some(raw_name.to_owned())))
        }
        _ => {
            let candidates = people
                .iter()
                .take(8)
                .map(|p| ProposalCandidate {
                    id: p.id,
                    label: person_display(p),
                    subtitle: p.role_title.clone().or_else(|| p.organization.clone()),
                })
                .collect();
            warnings.push(AssistantProposalWarning {
                code: "ambiguous_owner".to_owned(),
                blocking: true,
                field: Some("owner_id".to_owned()),
                resolved_value: None,
                source_text: Some(raw_name.to_owned()),
                candidates,
                duplicates: Vec::new(),
            });
            Ok((None, Some(raw_name.to_owned())))
        }
    }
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

async fn visible_committee(user: &User, id: Option<Uuid>) -> laravel::Result<(Option<Uuid>, Option<String>)> {
    let Some(id) = id else {
        return Ok((None, None));
    };
    let Some(committee) = Committee::find(id).await? else {
        return Ok((None, None));
    };
    if committee.deleted_at.is_some() || !user.can(CommitteePolicy::view, &committee).await? {
        return Ok((None, None));
    }
    Ok((Some(committee.id), Some(committee.name)))
}

async fn visible_note_ref(user: &User, id: Option<Uuid>) -> laravel::Result<(Option<Uuid>, Option<String>)> {
    let Some(id) = id else {
        return Ok((None, None));
    };
    let Some(note) = Note::find(id).await? else {
        return Ok((None, None));
    };
    if note.deleted_at.is_some() || !user.can(NotePolicy::view, &note).await? {
        return Ok((None, None));
    }
    Ok((Some(note.id), Some(note.title)))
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
    let mut warnings = Vec::new();
    if trimmed_title.is_empty() {
        warnings.push(AssistantProposalWarning {
            code: "missing_required".to_owned(),
            blocking: true,
            field: Some("title".to_owned()),
            resolved_value: None,
            source_text: None,
            candidates: Vec::new(),
            duplicates: Vec::new(),
        });
    }

    let (resolved_owner_id, resolved_owner_name) =
        resolve_owner(parse_uuid(owner_id.as_deref()), owner_name.as_deref(), &mut warnings).await?;

    let parsed_due = parse_date(due_date.as_deref()).map(|d| d.to_string());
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

    let (resolved_committee_id, resolved_committee_name) =
        visible_committee(&user, parse_uuid(committee_id.as_deref())).await?;
    let (resolved_note_id, resolved_note_title) =
        visible_note_ref(&user, parse_uuid(source_note_id.as_deref())).await?;

    let payload = json!({
        "title": trimmed_title,
        "description": description.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        "owner_id": resolved_owner_id,
        "owner_name": resolved_owner_name,
        "due_date": parsed_due,
        "priority": normalize_priority(priority.as_deref()),
        "committee_id": resolved_committee_id,
        "committee_name": resolved_committee_name,
        "source_note_id": resolved_note_id,
        "source_note_title": resolved_note_title,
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

    let current_owner_name = match task.owner_id {
        Some(pid) => Person::find(pid).await?.map(|p| person_display(&p)),
        None => None,
    };
    let current_committee_name = match task.committee_id {
        Some(cid) => Committee::find(cid).await?.map(|c| c.name),
        None => None,
    };

    let mut warnings = Vec::new();
    let mut changes = serde_json::Map::new();

    if let Some(raw_title) = title.as_deref().map(str::trim) {
        if raw_title.is_empty() {
            warnings.push(AssistantProposalWarning {
                code: "missing_required".to_owned(),
                blocking: true,
                field: Some("title".to_owned()),
                resolved_value: None,
                source_text: None,
                candidates: Vec::new(),
                duplicates: Vec::new(),
            });
        }
        changes.insert("title".to_owned(), json!(raw_title));
    }
    if let Some(raw_desc) = description {
        changes.insert("description".to_owned(), json!(raw_desc.trim()));
    }
    if owner_id.is_some() || owner_name.is_some() {
        let (resolved_id, resolved_name) =
            resolve_owner(parse_uuid(owner_id.as_deref()), owner_name.as_deref(), &mut warnings).await?;
        changes.insert("owner_id".to_owned(), json!(resolved_id));
        changes.insert("owner_name".to_owned(), json!(resolved_name));
    }
    if let Some(parsed_due) = parse_date(due_date.as_deref()).map(|d| d.to_string()) {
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
    if let Some(prio) = normalize_priority(priority.as_deref()) {
        changes.insert("priority".to_owned(), json!(prio));
    }
    if let Some(st) = normalize_task_status(status.as_deref()) {
        changes.insert("status".to_owned(), json!(st));
    }
    if committee_id.is_some() {
        let (cid, cname) = visible_committee(&user, parse_uuid(committee_id.as_deref())).await?;
        changes.insert("committee_id".to_owned(), json!(cid));
        changes.insert("committee_name".to_owned(), json!(cname));
    }

    let before_snapshot = json!({
        "title": task.title,
        "description": task.description,
        "owner_id": task.owner_id,
        "owner_name": current_owner_name,
        "due_date": task.due_date.map(|d| d.to_string()),
        "priority": priority_label(task.priority),
        "status": status_label(task.status),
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

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::CompleteTask,
            target_entity_type: Some("task".to_owned()),
            target_entity_id: Some(task.id),
            expected_revision: Some(task.revision),
            before_snapshot: json!({
                "title": task.title,
                "status": status_label(task.status),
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

    Ok(json!({ "proposed": true, "kind": "complete_task", "task_id": task.id }))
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

    record_draft_proposal(
        &agent.collector,
        DraftProposal {
            kind: AssistantProposalKind::ReopenTask,
            target_entity_type: Some("task".to_owned()),
            target_entity_id: Some(task.id),
            expected_revision: Some(task.revision),
            before_snapshot: json!({
                "title": task.title,
                "status": status_label(task.status),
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

    let trimmed_title = title.as_deref().map(str::trim).unwrap_or("").to_owned();
    let mut warnings = Vec::new();
    if trimmed_title.is_empty() {
        warnings.push(AssistantProposalWarning {
            code: "missing_required".to_owned(),
            blocking: true,
            field: Some("title".to_owned()),
            resolved_value: None,
            source_text: None,
            candidates: Vec::new(),
            duplicates: Vec::new(),
        });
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

    let resolved_date = parse_date(note_date.as_deref()).unwrap_or(today()?).to_string();
    let (resolved_committee_id, resolved_committee_name) =
        visible_committee(&user, parse_uuid(committee_id.as_deref())).await?;

    let payload = json!({
        "title": trimmed_title,
        "content": content.as_deref().map(str::trim).unwrap_or(""),
        "note_type": normalize_note_type(note_type.as_deref()),
        "note_date": resolved_date,
        "committee_id": resolved_committee_id,
        "committee_name": resolved_committee_name,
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
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| note.title.clone());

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
            payload: json!({
                "mode": mode_str,
                "title": next_title,
                "content": next_content,
            }),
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
    /// Whether to overwrite an existing reading on the same date.
    overwrite: Option<bool>,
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

    let mut warnings = Vec::new();
    let trimmed_value = value.as_deref().map(str::trim).unwrap_or("").to_owned();
    if trimmed_value.is_empty() || trimmed_value.parse::<Decimal>().is_err() {
        warnings.push(AssistantProposalWarning {
            code: "missing_required".to_owned(),
            blocking: true,
            field: Some("value".to_owned()),
            resolved_value: None,
            source_text: None,
            candidates: Vec::new(),
            duplicates: Vec::new(),
        });
    }

    let parsed_date = parse_date(reading_date.as_deref()).unwrap_or(today()?);
    if let Some(source) = reading_date_source.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        warnings.push(AssistantProposalWarning {
            code: "resolved_date".to_owned(),
            blocking: false,
            field: Some("reading_date".to_owned()),
            resolved_value: Some(parsed_date.to_string()),
            source_text: Some(source.to_owned()),
            candidates: Vec::new(),
            duplicates: Vec::new(),
        });
    }

    let existing_on_date = KpiReading::query()
        .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::reading_date.eq(parsed_date) & KpiReading::live())
        .first()
        .await?;
    let want_overwrite = overwrite.unwrap_or(existing_on_date.is_some());
    if let Some(ref existing) = existing_on_date {
        warnings.push(AssistantProposalWarning {
            code: "duplicate_reading_date".to_owned(),
            blocking: false,
            field: Some("reading_date".to_owned()),
            resolved_value: Some(existing.value.to_string()),
            source_text: Some(parsed_date.to_string()),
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
                "reading_date": parsed_date.to_string(),
                "note": note.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                "overwrite": want_overwrite,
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
            ("task", task.title, task.committee_id)
        }
        "kpi" => {
            let Some(kpi) = Kpi::find(id).await? else {
                return Ok(json!({ "error": "not_found" }));
            };
            if kpi.deleted_at.is_some() || !user.can(KpiPolicy::view, &kpi).await? {
                return Ok(json!({ "error": "not_found" }));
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
            ("person", person_display(&person), None)
        }
        _ => return Ok(json!({ "error": "unsupported_entity_type" })),
    };

    let trimmed_body = body.as_deref().map(str::trim).unwrap_or("").to_owned();
    let mut warnings = Vec::new();
    if trimmed_body.is_empty() {
        warnings.push(AssistantProposalWarning {
            code: "missing_required".to_owned(),
            blocking: true,
            field: Some("body".to_owned()),
            resolved_value: None,
            source_text: None,
            candidates: Vec::new(),
            duplicates: Vec::new(),
        });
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
