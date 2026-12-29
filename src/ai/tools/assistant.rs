use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use laravel::ai;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::actions::committees::CommitteeFilters;
use crate::actions::kpis::KpiFilters;
use crate::actions::notes::NoteFilters;
use crate::actions::people::PersonFilters;
use crate::actions::search::{MIN_QUERY_LENGTH, SearchMode, SearchQuery};
use crate::actions::tasks::TaskFilters;
use crate::actions::{committees, home, kpis, notes, people, tasks};
use crate::ai::agents::ExecutiveAssistantAgent;
use crate::models::{
    AssistantCitationRef, AssistantProposalKind, AssistantProposalWarning, Committee, CommitteeDecision,
    CommitteePolicy, CommitteeScope, DecisionStatus, KpiPolicy, Note, NotePolicy, NoteType, PersonPolicy, TaskPolicy,
    TaskPriority, ToolActivityStep, User, ViewerScope, VoiceCapture, VoiceCaptureStatus,
};
use crate::support::committees::{CommitteeSort, CommitteeView};
use crate::support::kpis::{Compare, KpiSort, KpiView};
use crate::support::notes::{NoteSort, NoteView};
use crate::support::people::PersonView;
use crate::support::search::normalize;
use crate::support::tasks::{TaskSort, TaskView, timezone, today};

const PAGE_ONLY: [&str; 17] = [
    "activity",
    "can_comment",
    "can_delete",
    "can_edit",
    "can_grant_access",
    "can_set_targets",
    "color_hue",
    "content_html",
    "deleted_op_id",
    "deleted_subtasks",
    "href",
    "initials",
    "liked",
    "max_pinned_comments",
    "next_decision_code",
    "rank",
    "sort_order",
];

/// One write proposal staged by an Assistant write tool during a turn (`ASST-W01`).
/// Persisted into `assistant_proposals` only when the turn finishes — never auto-applied.
#[derive(Clone, Debug)]
pub struct DraftProposal {
    pub kind: AssistantProposalKind,
    pub target_entity_type: Option<String>,
    pub target_entity_id: Option<Uuid>,
    pub expected_revision: Option<i64>,
    pub before_snapshot: Value,
    pub payload: Value,
    pub warnings: Vec<AssistantProposalWarning>,
}

/// Collects plain-language tool steps, verified visible record references, and staged write proposals
/// during one Assistant turn (`ASST-B06`, `ASST-B07`, `ASST-W01`). Never exposes raw JSON payloads or hidden records.
#[derive(Debug, Default)]
pub struct ToolRunCollector {
    steps: Vec<ToolActivityStep>,
    seen_citations: HashSet<(String, Uuid)>,
    citations: Vec<AssistantCitationRef>,
    proposals: Vec<DraftProposal>,
}

impl ToolRunCollector {
    pub fn record_step(&mut self, area: &str, records: Vec<AssistantCitationRef>) {
        let mut unique_step_records = Vec::new();
        let mut step_seen = HashSet::new();

        for record in records {
            if step_seen.insert((record.entity_type.clone(), record.id)) {
                if self.seen_citations.insert((record.entity_type.clone(), record.id)) {
                    self.citations.push(record.clone());
                }
                unique_step_records.push(record);
            }
        }

        self.steps.push(ToolActivityStep {
            area: area.to_owned(),
            source_count: u32::try_from(unique_step_records.len()).unwrap_or(u32::MAX),
            records: unique_step_records,
        });
    }

    pub fn record_proposal(&mut self, proposal: DraftProposal) {
        self.proposals.push(proposal);
    }

    pub fn snapshot(&self) -> (Vec<ToolActivityStep>, Vec<AssistantCitationRef>) {
        (self.steps.clone(), self.citations.clone())
    }

    pub fn snapshot_proposals(&self) -> Vec<DraftProposal> {
        self.proposals.clone()
    }
}

pub type SharedCollector = Arc<Mutex<ToolRunCollector>>;

pub(crate) async fn live_caller(user_id: Uuid) -> laravel::Result<Option<(User, Option<ViewerScope>)>> {
    let Some(user) = User::find(user_id).await? else {
        return Ok(None);
    };
    if !user.is_active {
        return Ok(None);
    }
    let viewer = user.viewer_scope().await?;
    Ok(Some((user, viewer)))
}

pub(crate) fn record_activity(collector: &SharedCollector, area: &str, records: Vec<AssistantCitationRef>) {
    if let Ok(mut guard) = collector.lock() {
        guard.record_step(area, records);
    }
}

pub(crate) fn record_draft_proposal(collector: &SharedCollector, proposal: DraftProposal) {
    if let Ok(mut guard) = collector.lock() {
        guard.record_proposal(proposal);
    }
}

fn shown(value: impl Serialize) -> laravel::Result<Value> {
    let mut value = serde_json::to_value(value).map_err(laravel::Error::from)?;
    trim_and_redact(&mut value);
    Ok(value)
}

/// Remove UI-only keys and redact hidden source-note IDs when the viewer cannot see the linked note (`ASST-B02`).
fn trim_and_redact(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.retain(|name, _| !PAGE_ONLY.contains(&name.as_str()));
            if fields.get("source_note").is_some_and(Value::is_null) {
                fields.remove("source_note_id");
            }
            fields.values_mut().for_each(trim_and_redact);
        }
        Value::Array(items) => items.iter_mut().for_each(trim_and_redact),
        _ => {}
    }
}

/// What the model sent, or nothing when it was left blank.
fn given(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|s| !s.is_empty())
}

pub(crate) fn parse_uuid(raw: Option<&str>) -> Option<Uuid> {
    given(raw)?.parse().ok()
}

pub(crate) fn parse_date(raw: Option<&str>) -> Option<Date> {
    given(raw)?.parse().ok()
}

/// A filter that cannot be read. It is never left out: the whole list would pass for the answer (`ASST-B05`).
fn unknown_filter(field: &str, value: &str, allowed: impl Serialize) -> Value {
    json!({
        "error": "invalid_filter",
        "field": field,
        "value": value,
        "allowed": allowed,
        "message": "Nothing was read. Send an allowed value, or leave the filter out.",
    })
}

fn choice<T: laravel::Enum + Serialize + DeserializeOwned>(field: &str, raw: Option<&str>) -> Result<Option<T>, Value> {
    let Some(sent) = given(raw) else {
        return Ok(None);
    };

    serde_json::from_value(json!(sent.to_ascii_lowercase()))
        .map(Some)
        .map_err(|_| unknown_filter(field, sent, T::VARIANTS))
}

fn id_filter(field: &str, raw: Option<&str>) -> Result<Option<Uuid>, Value> {
    match given(raw) {
        Some(sent) => sent
            .parse()
            .map(Some)
            .map_err(|_| unknown_filter(field, sent, "the record's UUID")),
        None => Ok(None),
    }
}

/// A record's ID, or `none` for the rows that name no record.
fn id_or_none(field: &str, raw: Option<&str>) -> Result<Option<String>, Value> {
    match given(raw) {
        Some(sent) if sent == "none" || sent.parse::<Uuid>().is_ok() => Ok(Some(sent.to_owned())),
        Some(sent) => Err(unknown_filter(field, sent, "the record's UUID, or `none`")),
        None => Ok(None),
    }
}

fn day_filter(field: &str, raw: Option<&str>) -> Result<Option<Date>, Value> {
    match given(raw) {
        Some(sent) => sent
            .parse()
            .map(Some)
            .map_err(|_| unknown_filter(field, sent, "a date as YYYY-MM-DD")),
        None => Ok(None),
    }
}

fn no_access_result() -> Value {
    json!({ "found": false })
}

pub(crate) fn cited(
    entity_type: &str,
    id: Uuid,
    committee_id: Option<Uuid>,
    title: impl Into<String>,
) -> AssistantCitationRef {
    AssistantCitationRef {
        entity_type: entity_type.to_owned(),
        id,
        committee_id,
        title: title.into(),
    }
}

/// 1. Home briefing: today's overview of overdue/due/waiting tasks, off-target KPIs, and pending committee decisions.
#[ai::tool]
pub async fn home_briefing(agent: &ExecutiveAssistantAgent) -> laravel::Result<Value> {
    let Some((_, viewer)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };

    let summary = home::summary(viewer).await?;
    let mut refs = Vec::new();
    for task in summary
        .tasks
        .overdue
        .items
        .iter()
        .chain(summary.tasks.today.items.iter())
        .chain(summary.tasks.waiting.items.iter())
    {
        refs.push(cited(
            "task",
            task.id,
            task.committee.as_ref().map(|c| c.id),
            &task.title,
        ));
    }
    for kpi in &summary.kpis.items {
        refs.push(cited("kpi", kpi.id, None, &kpi.name));
    }
    for decision in &summary.decisions.items {
        refs.push(cited(
            "decision",
            decision.id,
            Some(decision.committee_id),
            &decision.title,
        ));
    }
    record_activity(&agent.collector, "home", refs);

    let mut payload = shown(&summary)?;
    payload["today"] = json!(today()?);
    payload["timezone"] = json!(timezone());
    Ok(payload)
}

/// 2. Bilingual keyword and semantic hybrid search across tasks, notes, committees, decisions, KPIs, and people.
#[ai::tool]
pub async fn hybrid_search(
    agent: &ExecutiveAssistantAgent,
    /// Search phrase (at least 2 characters, Arabic or English).
    query: String,
    /// Optional mode: `hybrid` (default), `keyword`, or `semantic`.
    mode: Option<String>,
    /// Optional maximum total hits (1..20).
    limit: Option<u64>,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };

    let trimmed = query.trim();
    if trimmed.chars().count() < MIN_QUERY_LENGTH {
        return Ok(json!({ "hits": [], "total": 0 }));
    }

    let mode = match choice::<SearchMode>("mode", mode.as_deref()) {
        Ok(mode) => mode,
        Err(unknown) => return Ok(unknown),
    };
    let search_query = SearchQuery {
        q: Some(trimmed.to_owned()),
        limit: limit.map(|n| (n as usize).clamp(1, 20)),
        mode,
    };
    let result = search_query.run(&user).await?;

    let mut refs = Vec::new();
    for hit in &result.hits {
        let entity_type = match hit.module {
            "tasks" => "task",
            "notes" => "note",
            "committees" => "committee",
            "decisions" => "decision",
            "kpis" => "kpi",
            "people" => "person",
            _ => continue,
        };
        let committee_id = if entity_type == "decision" {
            extract_committee_id_from_href(&hit.href)
        } else {
            None
        };
        refs.push(cited(entity_type, hit.id, committee_id, &hit.title));
    }
    record_activity(&agent.collector, "search", refs);

    shown(&result)
}

fn extract_committee_id_from_href(href: &str) -> Option<Uuid> {
    let query = href.split_once('?')?.1;
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == "panel")
        .and_then(|(_, v)| v.parse().ok())
}

/// 3. List tasks visible to the signed-in user with filters for view, priority, due date, owner, committee, or text.
#[ai::tool]
#[allow(clippy::too_many_arguments)]
pub async fn tasks_list(
    agent: &ExecutiveAssistantAgent,
    /// Optional view: `all` (default: every open task that is not snoozed), `inbox`, `next`, `waiting`, `someday`,
    /// `today` (due by today), `overdue`, `upcoming` (due in the next 7 days only), `snoozed`, `completed`, `closed`.
    /// Finished tasks are only in the last two. For what falls due later than 7 days from now, such as in a month, read
    /// `all` with sort `due_date`, page by page until past the last date asked about.
    view: Option<String>,
    /// Optional priority: `low`, `medium`, `high`, `urgent`.
    priority: Option<String>,
    /// Optional exact due date (`YYYY-MM-DD`).
    due: Option<String>,
    /// Optional owner person UUID.
    owner_id: Option<String>,
    /// Optional committee UUID.
    committee_id: Option<String>,
    /// Optional text filter.
    search: Option<String>,
    /// Optional sort order: `due_date`, `priority`, `title`, `created_at`, `updated_at`.
    sort: Option<String>,
    /// Optional 1-based page number.
    page: Option<u64>,
) -> laravel::Result<Value> {
    let Some((user, viewer)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    if user.authorize(TaskPolicy::view_any, ()).await.is_err() {
        return Ok(no_access_result());
    }

    let filters = || -> Result<TaskFilters, Value> {
        Ok(TaskFilters {
            view: choice::<TaskView>("view", view.as_deref())?,
            q: search.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            sort: choice::<TaskSort>("sort", sort.as_deref())?,
            priority: choice::<TaskPriority>("priority", priority.as_deref())?,
            due: day_filter("due", due.as_deref())?,
            owner: id_filter("owner_id", owner_id.as_deref())?,
            committee: id_filter("committee_id", committee_id.as_deref())?,
            panel: None,
        })
    };
    let filters = match filters() {
        Ok(filters) => filters,
        Err(unknown) => return Ok(unknown),
    };

    let paginator = tasks::list(&filters.query(TaskView::All, viewer), Some(page.unwrap_or(1).max(1))).await?;
    let total = paginator.total();
    let current_page = paginator.current_page();
    let last_page = paginator.last_page();
    let items = paginator.into_items();

    let refs = items
        .iter()
        .map(|task| cited("task", task.id, task.committee.as_ref().map(|c| c.id), &task.title))
        .collect();
    record_activity(&agent.collector, "tasks", refs);

    Ok(json!({
        "items": shown(&items)?,
        "page": current_page,
        "last_page": last_page,
        "total": total,
    }))
}

/// 4. Get full details of a single visible task, including subtasks, owner, committee, and comments.
#[ai::tool]
pub async fn tasks_get(
    agent: &ExecutiveAssistantAgent,
    /// Task UUID.
    id: String,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    let Some(task_id) = parse_uuid(Some(&id)) else {
        return Ok(no_access_result());
    };

    let Some(detail) = tasks::open_record(&user, Some(task_id)).await? else {
        record_activity(&agent.collector, "tasks", Vec::new());
        return Ok(no_access_result());
    };

    let mut refs = vec![cited(
        "task",
        detail.row.id,
        detail.row.committee.as_ref().map(|c| c.id),
        &detail.row.title,
    )];
    if let Some(ref committee) = detail.row.committee {
        refs.push(cited("committee", committee.id, None, &committee.name));
    }
    if let Some(ref source_note) = detail.row.source_note {
        refs.push(cited("note", source_note.id, None, &source_note.title));
    }
    record_activity(&agent.collector, "tasks", refs);

    shown(&detail)
}

/// 5. List notes and meeting minutes visible to the signed-in user.
#[ai::tool]
#[allow(clippy::too_many_arguments)]
pub async fn notes_list(
    agent: &ExecutiveAssistantAgent,
    /// Optional view: `all` (default), `this_week`, `archived`.
    view: Option<String>,
    /// Optional note type: `board_meeting`, `executive_meeting`, `sector_meeting`, `one_on_one`, `personal`, `other`.
    note_type: Option<String>,
    /// Optional tag name.
    tag: Option<String>,
    /// Optional mentioned person UUID.
    person_id: Option<String>,
    /// Optional committee UUID.
    committee_id: Option<String>,
    /// Optional text filter.
    search: Option<String>,
    /// Optional sort order: `title`, `created_at`.
    sort: Option<String>,
    /// Optional 1-based page number.
    page: Option<u64>,
) -> laravel::Result<Value> {
    let Some((user, viewer)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    if user.authorize(NotePolicy::view_any, ()).await.is_err() {
        return Ok(no_access_result());
    }

    let filters = || -> Result<NoteFilters, Value> {
        Ok(NoteFilters {
            view: choice::<NoteView>("view", view.as_deref())?,
            sort: choice::<NoteSort>("sort", sort.as_deref())?,
            q: search.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            note_type: choice::<NoteType>("note_type", note_type.as_deref())?,
            tag: tag.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            person: id_filter("person_id", person_id.as_deref())?,
            committee: id_filter("committee_id", committee_id.as_deref())?,
            panel: None,
        })
    };
    let filters = match filters() {
        Ok(filters) => filters,
        Err(unknown) => return Ok(unknown),
    };

    let paginator = notes::list(&filters.query(viewer), Some(page.unwrap_or(1).max(1))).await?;
    let total = paginator.total();
    let current_page = paginator.current_page();
    let last_page = paginator.last_page();
    let items = paginator.into_items();

    let refs = items
        .iter()
        .map(|note| cited("note", note.id, note.committee.as_ref().map(|c| c.id), &note.title))
        .collect();
    record_activity(&agent.collector, "notes", refs);

    Ok(json!({
        "items": shown(&items)?,
        "page": current_page,
        "last_page": last_page,
        "total": total,
    }))
}

/// 6. Read a single visible note including its Markdown content, participants, and linked tasks.
#[ai::tool]
pub async fn notes_get(
    agent: &ExecutiveAssistantAgent,
    /// Note UUID.
    id: String,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    let Some(note_id) = parse_uuid(Some(&id)) else {
        return Ok(no_access_result());
    };

    let Some(detail) = notes::open_record(&user, Some(note_id)).await? else {
        record_activity(&agent.collector, "notes", Vec::new());
        return Ok(no_access_result());
    };

    let mut refs = vec![cited(
        "note",
        detail.row.id,
        detail.row.committee.as_ref().map(|c| c.id),
        &detail.row.title,
    )];
    if let Some(ref committee) = detail.row.committee {
        refs.push(cited("committee", committee.id, None, &committee.name));
    }
    record_activity(&agent.collector, "notes", refs);

    shown(&detail)
}

/// 7. List committees the signed-in user can access.
#[ai::tool]
pub async fn committees_list(
    agent: &ExecutiveAssistantAgent,
    /// Optional view: `active` (default), `archived`, `all`, or active ones with tasks that are `overdue`, `today`, `open`
    /// or `completed`.
    view: Option<String>,
    /// Optional scope: `internal`, `external`.
    scope: Option<String>,
    /// Optional sort order: `name`, `status`, `open_tasks`, `manual`.
    sort: Option<String>,
    /// Optional text filter.
    search: Option<String>,
    /// Optional 1-based page number.
    page: Option<u64>,
) -> laravel::Result<Value> {
    let Some((user, viewer)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    if user.authorize(CommitteePolicy::view_any, ()).await.is_err() {
        return Ok(no_access_result());
    }

    let filters = || -> Result<CommitteeFilters, Value> {
        Ok(CommitteeFilters {
            view: choice::<CommitteeView>("view", view.as_deref())?,
            q: search.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            scope: choice::<CommitteeScope>("scope", scope.as_deref())?,
            sort: choice::<CommitteeSort>("sort", sort.as_deref())?,
            panel: None,
        })
    };
    let filters = match filters() {
        Ok(filters) => filters,
        Err(unknown) => return Ok(unknown),
    };

    let paginator = committees::list(&filters.query(viewer), Some(page.unwrap_or(1).max(1))).await?;
    let total = paginator.total();
    let current_page = paginator.current_page();
    let last_page = paginator.last_page();
    let items = paginator.into_items();

    let refs = items
        .iter()
        .map(|committee| cited("committee", committee.id, None, &committee.name))
        .collect();
    record_activity(&agent.collector, "committees", refs);

    Ok(json!({
        "items": shown(&items)?,
        "page": current_page,
        "last_page": last_page,
        "total": total,
    }))
}

/// 8. Read a single visible committee with its members, decisions, open tasks, and notes.
#[ai::tool]
pub async fn committees_get(
    agent: &ExecutiveAssistantAgent,
    /// Committee UUID.
    id: String,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    let Some(committee_id) = parse_uuid(Some(&id)) else {
        return Ok(no_access_result());
    };

    let Some(detail) = committees::open_record(&user, Some(committee_id)).await? else {
        record_activity(&agent.collector, "committees", Vec::new());
        return Ok(no_access_result());
    };

    let mut refs = vec![cited("committee", detail.row.id, None, &detail.row.name)];
    for decision in &detail.decisions {
        refs.push(cited("decision", decision.id, Some(detail.row.id), &decision.title));
    }
    for task in &detail.tasks {
        refs.push(cited("task", task.id, Some(detail.row.id), &task.title));
    }
    for note in &detail.notes {
        refs.push(cited("note", note.id, Some(detail.row.id), &note.title));
    }
    record_activity(&agent.collector, "committees", refs);

    shown(&detail)
}

/// 9. List committee decisions visible to the signed-in user, filterable by committee, status, or text.
#[ai::tool]
pub async fn decisions_list(
    agent: &ExecutiveAssistantAgent,
    /// Optional committee UUID to scope decisions to one committee.
    committee_id: Option<String>,
    /// Optional decision status: `pending_implementation`, `implemented`, `deferred`, `superseded`.
    status: Option<String>,
    /// Optional text filter.
    search: Option<String>,
    /// Optional 1-based page number.
    page: Option<u64>,
) -> laravel::Result<Value> {
    let Some((user, viewer)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    if user.authorize(CommitteePolicy::view_any, ()).await.is_err() {
        return Ok(no_access_result());
    }

    let committee_filter = match id_filter("committee_id", committee_id.as_deref()) {
        Ok(committee) => committee,
        Err(unknown) => return Ok(unknown),
    };
    let status_filter = match choice::<DecisionStatus>("status", status.as_deref()) {
        Ok(status) => status,
        Err(unknown) => return Ok(unknown),
    };
    let needle = search.as_deref().map(normalize).filter(|s| !s.is_empty());

    let visible_committee = match Committee::visible_to(viewer) {
        Some(scope) => Committee::live() & scope,
        None => Committee::live(),
    };

    let per_page = 25_u64;
    let current_page = page.unwrap_or(1).max(1);
    let paginator = CommitteeDecision::query()
        .filter(CommitteeDecision::live())
        .filter(CommitteeDecision::committee.exists_where(visible_committee))
        .filter(CommitteeDecision::committee_id.eq_if_some(committee_filter))
        .filter(CommitteeDecision::status.eq_if_some(status_filter))
        .filter(CommitteeDecision::search_text.contains_if_some(needle))
        .with(CommitteeDecision::committee)
        .with_where(CommitteeDecision::source_note, Note::visible_to(viewer))
        .order_by(CommitteeDecision::decision_date.desc())
        .order_by(CommitteeDecision::id.desc())
        .paginate(per_page)
        .page(current_page)
        .await?;

    let total = paginator.total();
    let last_page = paginator.last_page();
    let decisions = paginator.into_items();

    let mut refs = Vec::new();
    let items: Vec<Value> = decisions
        .into_iter()
        .map(|decision| {
            let committee = decision.committee.try_loaded();
            let committee_name = committee.map(|c| c.name.clone());
            let source_note = decision.source_note.try_loaded().and_then(Option::as_ref);
            refs.push(cited(
                "decision",
                decision.id,
                Some(decision.committee_id),
                format!("{} · {}", decision.reference_code, decision.title),
            ));
            if let Some(c) = committee {
                refs.push(cited("committee", c.id, None, &c.name));
            }
            if let Some(note) = source_note {
                refs.push(cited("note", note.id, note.committee_id, &note.title));
            }
            json!({
                "id": decision.id,
                "committee_id": decision.committee_id,
                "committee_name": committee_name,
                "reference_code": decision.reference_code,
                "title": decision.title,
                "rationale": decision.rationale,
                "decision_date": decision.decision_date,
                "status": decision.status,
                "source_note": source_note.map(|n| json!({ "id": n.id, "title": n.title })),
            })
        })
        .collect();

    record_activity(&agent.collector, "decisions", refs);

    Ok(json!({
        "items": items,
        "page": current_page,
        "last_page": last_page,
        "total": total,
    }))
}

/// 10. List KPIs visible to the signed-in user with latest readings, targets, and status.
#[ai::tool]
#[allow(clippy::too_many_arguments)]
pub async fn kpis_list(
    agent: &ExecutiveAssistantAgent,
    /// Optional view: `all` (default), `attention`, `on_target`, `near_target`, `off_target`, `no_data`, `stale`,
    /// `no_target`.
    view: Option<String>,
    /// Optional objective UUID or `none`.
    objective_id: Option<String>,
    /// Optional category name.
    category: Option<String>,
    /// Optional owner person UUID or `none`.
    owner_id: Option<String>,
    /// Optional period to read against instead of the current one: `previous`, `next`.
    period: Option<String>,
    /// Optional text filter.
    search: Option<String>,
    /// Optional sort order: `attention`, `status`, `name`, `change`.
    sort: Option<String>,
    /// Optional 1-based page number.
    page: Option<u64>,
) -> laravel::Result<Value> {
    let Some((user, viewer)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    if user.authorize(KpiPolicy::view_any, ()).await.is_err() {
        return Ok(no_access_result());
    }

    let filters = || -> Result<KpiFilters, Value> {
        Ok(KpiFilters {
            view: choice::<KpiView>("view", view.as_deref())?,
            q: search.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            sort: choice::<KpiSort>("sort", sort.as_deref())?,
            objective: id_or_none("objective_id", objective_id.as_deref())?,
            category: category.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            owner: id_or_none("owner_id", owner_id.as_deref())?,
            period: choice::<Compare>("period", period.as_deref())?,
            panel: None,
        })
    };
    let filters = match filters() {
        Ok(filters) => filters,
        Err(unknown) => return Ok(unknown),
    };

    let paginator = kpis::list(&filters.query(viewer), Some(page.unwrap_or(1).max(1))).await?;
    let total = paginator.total();
    let current_page = paginator.current_page();
    let last_page = paginator.last_page();
    let items = paginator.into_items();

    let refs = items.iter().map(|kpi| cited("kpi", kpi.id, None, &kpi.name)).collect();
    record_activity(&agent.collector, "kpis", refs);

    Ok(json!({
        "items": shown(&items)?,
        "page": current_page,
        "last_page": last_page,
        "total": total,
    }))
}

/// 11. Read a single visible KPI with its readings history, targets, owner, and comments.
#[ai::tool]
pub async fn kpis_get(
    agent: &ExecutiveAssistantAgent,
    /// KPI UUID.
    id: String,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    let Some(kpi_id) = parse_uuid(Some(&id)) else {
        return Ok(no_access_result());
    };

    let Some(detail) = kpis::open_record(&user, Some(kpi_id)).await? else {
        record_activity(&agent.collector, "kpis", Vec::new());
        return Ok(no_access_result());
    };

    let refs = vec![cited("kpi", detail.row.id, None, &detail.row.name)];
    record_activity(&agent.collector, "kpis", refs);

    shown(&detail)
}

/// 12a. List people in the workspace directory visible to the signed-in user.
#[ai::tool]
pub async fn people_list(
    agent: &ExecutiveAssistantAgent,
    /// Optional view: `all` (default), `assignable`, `internal`, `external`.
    view: Option<String>,
    /// Optional tag filter.
    tag: Option<String>,
    /// Optional organization filter.
    organization: Option<String>,
    /// Optional name/text search.
    search: Option<String>,
    /// Optional 1-based page number.
    page: Option<u64>,
) -> laravel::Result<Value> {
    let Some((user, viewer)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    if user.authorize(PersonPolicy::view_any, ()).await.is_err() {
        return Ok(no_access_result());
    }

    let filters = || -> Result<PersonFilters, Value> {
        Ok(PersonFilters {
            view: choice::<PersonView>("view", view.as_deref())?,
            q: search.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            tag: tag.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            organization: organization.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()),
            panel: None,
        })
    };
    let filters = match filters() {
        Ok(filters) => filters,
        Err(unknown) => return Ok(unknown),
    };

    let paginator = people::list(&filters.query(viewer), Some(page.unwrap_or(1).max(1))).await?;
    let total = paginator.total();
    let current_page = paginator.current_page();
    let last_page = paginator.last_page();
    let items = paginator.into_items();

    let refs = items
        .iter()
        .map(|person| {
            let label = person
                .display_name
                .as_deref()
                .filter(|s| !s.is_empty())
                .unwrap_or(&person.full_name);
            cited("person", person.id, None, label)
        })
        .collect();
    record_activity(&agent.collector, "people", refs);

    Ok(json!({
        "items": shown(&items)?,
        "page": current_page,
        "last_page": last_page,
        "total": total,
    }))
}

/// 12b. Read one visible person's details, open tasks, recent notes, and comments.
#[ai::tool]
pub async fn people_get(
    agent: &ExecutiveAssistantAgent,
    /// Person UUID.
    id: String,
) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };
    let Some(person_id) = parse_uuid(Some(&id)) else {
        return Ok(no_access_result());
    };

    let Some(detail) = people::open_record(&user, Some(person_id)).await? else {
        record_activity(&agent.collector, "people", Vec::new());
        return Ok(no_access_result());
    };

    let label = detail
        .row
        .display_name
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(&detail.row.full_name);
    let refs = vec![cited("person", detail.row.id, None, label)];
    record_activity(&agent.collector, "people", refs);

    shown(&detail)
}

/// 12c. List the signed-in user's own pending or awaiting-review voice recordings in `/voice` (التسجيلات).
#[ai::tool]
pub async fn pending_recordings(agent: &ExecutiveAssistantAgent) -> laravel::Result<Value> {
    let Some((user, _)) = live_caller(agent.user_id).await? else {
        return Ok(no_access_result());
    };

    let now: laravel::time::Timestamp = laravel::now().into();
    let pending_statuses = [
        VoiceCaptureStatus::PendingTranscription,
        VoiceCaptureStatus::Transcribing,
        VoiceCaptureStatus::Transcribed,
        VoiceCaptureStatus::Planning,
        VoiceCaptureStatus::Ready,
        VoiceCaptureStatus::PartiallyReviewed,
    ];

    let captures = VoiceCapture::query()
        .filter(VoiceCapture::owner_id.eq(user.id) & VoiceCapture::status.is_in(pending_statuses))
        .order_by(VoiceCapture::created_at.desc())
        .order_by(VoiceCapture::id.desc())
        .limit(20)
        .get()
        .await?;

    let items: Vec<Value> = captures
        .iter()
        .map(|capture| {
            let expired = capture.is_transcript_expired(now);
            let snippet = (!expired)
                .then_some(capture.transcript.as_deref())
                .flatten()
                .map(|text| text.chars().take(240).collect::<String>());
            json!({
                "id": capture.id,
                "mode": capture.mode,
                "status": if expired { VoiceCaptureStatus::Expired } else { capture.status },
                "duration_seconds": capture.duration_seconds,
                "captured_at": capture.captured_at,
                "transcript_snippet": snippet,
            })
        })
        .collect();

    record_activity(&agent.collector, "recordings", Vec::new());

    Ok(json!({
        "count": items.len(),
        "items": items,
    }))
}
