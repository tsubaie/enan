use laravel::http::StatusCode;
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::str::{self, Uuid};
use laravel::validation::{InvalidInput, Validate, ValidationError};
use rmcp::model::{Tool, ToolAnnotations};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::actions;
use crate::actions::committees::CommitteeFilters;
use crate::actions::kpis::{KpiFilters, Named, NewReading};
use crate::actions::notes::NoteFilters;
use crate::actions::people::PersonFilters;
use crate::actions::search::{MIN_QUERY_LENGTH, SearchMode, SearchQuery};
use crate::actions::tasks::{AtRevision, Completion, EditTask, TaskFilters};
use crate::models::{
    CommitteePolicy, CommitteeScope, Kpi, KpiPolicy, Note, NotePolicy, NoteType, PersonPolicy, Task, TaskPolicy,
    TaskPriority, TaskStatus, User,
};
use crate::support::committees::{CommitteeSort, CommitteeView};
use crate::support::kpis::{Compare, KpiSort, KpiView};
use crate::support::notes::{NoteSort, NoteView};
use crate::support::people::PersonView;
use crate::support::tasks::{TaskSort, TaskView, timezone, today};

/// The arguments whose names say more than the page's own query string does.
const RENAMED: [(&str, &str); 6] = [
    ("query", "q"),
    ("search", "q"),
    ("owner_id", "owner"),
    ("committee_id", "committee"),
    ("person_id", "person"),
    ("objective_id", "objective"),
];

/// What a page needs to draw a record and Claude does not.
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

/// An answer Claude can act on.
#[derive(Debug, Serialize)]
pub struct Refusal {
    pub code: &'static str,
    pub message: String,
}

impl Refusal {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn to_json(&self) -> String {
        json!(self).to_string()
    }
}

pub enum ToolError {
    Refused(Refusal),
    Failed(laravel::Error),
}

impl From<laravel::Error> for ToolError {
    /// The refusals of a policy or a page's own check are answers; anything else is a failure.
    fn from(error: laravel::Error) -> Self {
        if let Some(refused) = error.downcast_ref::<InvalidInput>() {
            return refusal_of(refused);
        }

        match error.status() {
            StatusCode::NOT_FOUND => not_found(),
            StatusCode::FORBIDDEN => Self::Refused(Refusal::new("forbidden", error.to_string())),
            _ => Self::Failed(error),
        }
    }
}

impl From<ValidationError> for ToolError {
    fn from(error: ValidationError) -> Self {
        match error {
            ValidationError::Invalid(errors) => refusal_of(&errors),
            ValidationError::Failed(error) => error.into(),
        }
    }
}

fn refusal_of(errors: &InvalidInput) -> ToolError {
    let errors = errors.errors();
    let messages: Vec<String> = errors
        .iter()
        .flat_map(|(field, messages)| messages.iter().map(move |message| (field, message)))
        .map(|(field, message)| format!("{}: {}", argument_of(field), explained(message)))
        .collect();
    let conflict = errors
        .iter()
        .any(|(_, messages)| messages.iter().any(|message| message == "conflict"));
    let code = if conflict { "conflict" } else { "validation" };

    ToolError::Refused(Refusal::new(code, messages.join(" ")))
}

/// The pages translate these words; Claude is told what they mean.
fn explained(message: &str) -> &str {
    match message {
        "conflict" => {
            "The record has changed since it was read, or its state does not allow this. Read it again before retrying."
        }
        "archived" => "This committee is archived and takes no new work.",
        "duplicate" => "There is already a reading on this date.",
        "too_early" => "A reading cannot be dated before 1900.",
        "rule_violation" => "This value is not allowed here.",
        message => message,
    }
}

fn not_found() -> ToolError {
    ToolError::Refused(Refusal::new(
        "not_found",
        "There is no such record, or the member may not see it.",
    ))
}

fn invalid(message: impl Into<String>) -> ToolError {
    ToolError::Refused(Refusal::new("validation", message))
}

/// `q` is `query` in one tool and `search` in the lists.
fn argument_of(field: &str) -> &str {
    match field {
        "q" => "the search text",
        field => RENAMED
            .iter()
            .find(|(_, name)| *name == field)
            .map_or(field, |(argument, _)| argument),
    }
}

fn tool(name: &'static str, description: &'static str, properties: Value, required: &[&str]) -> Tool {
    let Value::Object(schema) = json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    }) else {
        unreachable!("the literal above is an object")
    };

    Tool::new(name, description, schema).with_annotations(ToolAnnotations::new().read_only(true).open_world(false))
}

/// MCP-B18: a tool that changes records. `replaces`: whether it can write over what was there.
fn change(name: &'static str, description: &'static str, properties: Value, required: &[&str], replaces: bool) -> Tool {
    tool(name, description, properties, required).with_annotations(
        ToolAnnotations::new()
            .read_only(false)
            .destructive(replaces)
            .idempotent(false)
            .open_world(false),
    )
}

/// MCP-B20: what the member must have allowed first.
pub fn changes_records(tool: &Tool) -> bool {
    tool.annotations
        .as_ref()
        .is_none_or(|about| about.read_only_hint != Some(true))
}

fn list(name: &'static str, description: &'static str, mut filters: Value) -> Tool {
    filters["search"] = json!({"type": "string", "description": "Text to look for"});
    filters["page"] = json!({"type": "integer", "minimum": 1, "description": "1 unless given"});

    tool(name, description, filters, &[])
}

fn get(name: &'static str, description: &'static str) -> Tool {
    tool(name, description, json!({"id": id()}), &["id"])
}

fn id() -> Value {
    json!({"type": "string", "format": "uuid"})
}

fn one_of(values: impl Serialize) -> Value {
    json!({"type": "string", "enum": values})
}

fn or_null(schema: &Value) -> Value {
    json!({"anyOf": [schema, {"type": "null"}]})
}

/// MCP-B13, MCP-B18: the tools, as Claude is told of them.
pub fn all() -> Vec<Tool> {
    let id_or_none = json!({"type": "string", "description": "An id, or `none`"});
    let text = json!({"type": "string"});
    let day = json!({"type": "string", "format": "date"});
    let revision = json!({"type": "integer", "description": "The record's `revision` as last read"});
    let owner = json!({"type": "string", "format": "uuid", "description": "A person whose `is_assignable` is true"});
    let statuses: Vec<TaskStatus> = TaskStatus::VARIANTS
        .iter()
        .copied()
        .filter(|status| !status.is_finished())
        .collect();

    vec![
        tool(
            "search",
            "Search tasks, notes, people, committees, decisions and KPIs. Uses hybrid keyword and meaning search \
             by default when semantic search is enabled, or `keyword` / `semantic` when requested.",
            json!({
                "query": {"type": "string", "description": "At least two letters"},
                "limit": {"type": "integer", "minimum": 1, "maximum": 20},
                "mode": one_of(SearchMode::VARIANTS),
            }),
            &["query"],
        ),
        tool(
            "home_get",
            "What needs attention now: late and upcoming tasks, KPIs off target and pending decisions, \
             with today's date and the workspace's time zone.",
            json!({}),
            &[],
        ),
        list(
            "tasks_list",
            "List tasks. Without a view, the member's usual one. `upcoming` is the next 7 days only: for what falls due \
             later, read `all` with sort `due_date`, page by page until past the last date asked about.",
            json!({
                "view": one_of(TaskView::VARIANTS),
                "sort": one_of(TaskSort::VARIANTS),
                "priority": one_of(TaskPriority::VARIANTS),
                "due": {"type": "string", "format": "date", "description": "Only tasks due on this day"},
                "owner_id": id(),
                "committee_id": id(),
            }),
        ),
        get("tasks_get", "Read one task with its subtasks and comments."),
        list(
            "notes_list",
            "List notes and meeting minutes, without their text.",
            json!({
                "view": one_of(NoteView::VARIANTS),
                "sort": one_of(NoteSort::VARIANTS),
                "note_type": one_of(NoteType::VARIANTS),
                "tag": text,
                "person_id": id(),
                "committee_id": id(),
            }),
        ),
        get(
            "notes_get",
            "Read one note: its Markdown text, participants and the tasks that came out of it.",
        ),
        list(
            "committees_list",
            "List committees.",
            json!({
                "view": one_of(CommitteeView::VARIANTS),
                "scope": one_of(CommitteeScope::VARIANTS),
                "sort": one_of(CommitteeSort::VARIANTS),
            }),
        ),
        get(
            "committees_get",
            "Read one committee with its members, decisions, open tasks and notes.",
        ),
        list(
            "kpis_list",
            "List KPIs, each with its latest reading, target and status.",
            json!({
                "view": one_of(KpiView::VARIANTS),
                "sort": one_of(KpiSort::VARIANTS),
                "objective_id": id_or_none,
                "category": text,
                "owner_id": id_or_none,
                "period": one_of(Compare::VARIANTS),
            }),
        ),
        get("kpis_get", "Read one KPI with its readings, targets and comments."),
        list(
            "people_list",
            "List the directory of people.",
            json!({
                "view": one_of(PersonView::VARIANTS),
                "tag": text,
                "organization": text,
            }),
        ),
        get(
            "people_get",
            "Read one person: contact details, open tasks, recent notes and comments.",
        ),
        change(
            "tasks_create",
            "Create a task, or a subtask when `parent_id` is given.",
            json!({
                "title": text,
                "description": text,
                "status": one_of(&statuses),
                "priority": one_of(TaskPriority::VARIANTS),
                "due_date": day,
                "owner_id": owner,
                "committee_id": id(),
                "parent_id": id(),
                "source_note_id": {"type": "string", "format": "uuid", "description": "The note the task comes out of"},
            }),
            &["title"],
            false,
        ),
        change(
            "tasks_update",
            "Change an open task. Only the fields given change; null clears one.",
            json!({
                "id": id(),
                "revision": revision,
                "title": text,
                "description": or_null(&text),
                "status": one_of(&statuses),
                "priority": or_null(&one_of(TaskPriority::VARIANTS)),
                "due_date": or_null(&day),
                "owner_id": or_null(&owner),
                "committee_id": or_null(&id()),
            }),
            &["id", "revision"],
            true,
        ),
        change(
            "tasks_complete",
            "Complete a task. Refused while it has open subtasks.",
            json!({"id": id(), "revision": revision}),
            &["id", "revision"],
            false,
        ),
        change(
            "tasks_reopen",
            "Reopen a completed task as a next action.",
            json!({"id": id(), "revision": revision}),
            &["id", "revision"],
            false,
        ),
        change(
            "notes_create",
            "Create a note. Its content is Markdown, and its date is today unless given.",
            json!({
                "title": text,
                "content": text,
                "note_type": one_of(NoteType::VARIANTS),
                "note_date": day,
                "committee_id": id(),
            }),
            &["title"],
            false,
        ),
        change(
            "notes_update",
            "Change a note. Only the fields given change. `content` replaces the whole text and `tags` the whole list: \
             read the note with `notes_get` first, and keep everything you were not asked to change.",
            json!({
                "id": id(),
                "revision": revision,
                "title": text,
                "content": or_null(&text),
                "note_type": or_null(&one_of(NoteType::VARIANTS)),
                "note_date": day,
                "committee_id": or_null(&id()),
                "tags": {"type": "array", "items": text},
            }),
            &["id", "revision"],
            true,
        ),
        change(
            "kpi_readings_add",
            "Add a reading to a KPI. Refused when that date already has one.",
            json!({
                "kpi_id": id(),
                "reading_date": day,
                "value": {"type": "number"},
                "note": text,
            }),
            &["kpi_id", "reading_date", "value"],
            false,
        ),
        change(
            "comments_add",
            "Comment on a task, a person or a KPI, in the member's name.",
            json!({
                "entity_type": {"type": "string", "enum": ["task", "person", "kpi"]},
                "entity_id": id(),
                "body": text,
            }),
            &["entity_type", "entity_id", "body"],
            false,
        ),
    ]
}

/// MCP-B16: each tool is the matching page's own filters, policies and actions.
pub async fn call(tool: &Tool, user: &User, mut arguments: Map<String, Value>) -> Result<Value, ToolError> {
    let known = tool.input_schema.get("properties").and_then(Value::as_object);
    if let Some(name) = arguments
        .keys()
        .find(|name| known.is_none_or(|known| !known.contains_key(*name)))
    {
        return Err(invalid(format!("{name}: there is no such argument.")));
    }
    let viewer = user.viewer_scope().await?;

    match tool.name.as_ref() {
        "search" => {
            let phrase = arguments.get("query").and_then(Value::as_str).unwrap_or_default();
            if phrase.trim().chars().count() < MIN_QUERY_LENGTH {
                return Err(invalid(format!(
                    "query: must have at least {MIN_QUERY_LENGTH} letters."
                )));
            }
            let found: SearchQuery = parsed(arguments).await?;

            shown(found.run(user).await?)
        }
        "home_get" => {
            let mut home = shown(actions::home::summary(viewer).await?)?;
            home["today"] = json!(today()?);
            home["timezone"] = json!(timezone());

            Ok(home)
        }
        "tasks_list" => {
            let (filters, page) = listing::<TaskFilters>(arguments).await?;
            user.authorize(TaskPolicy::view_any, ()).await?;

            let default_view = actions::tasks::default_view(viewer).await?;

            rows(actions::tasks::list(&filters.query(default_view, viewer), page).await?)
        }
        "tasks_get" => record(actions::tasks::open_record(user, Some(taken_id(&mut arguments, "id")?)).await?),
        "notes_list" => {
            let (filters, page) = listing::<NoteFilters>(arguments).await?;
            user.authorize(NotePolicy::view_any, ()).await?;

            rows(actions::notes::list(&filters.query(viewer), page).await?)
        }
        "notes_get" => record(actions::notes::open_record(user, Some(taken_id(&mut arguments, "id")?)).await?),
        "committees_list" => {
            let (filters, page) = listing::<CommitteeFilters>(arguments).await?;
            user.authorize(CommitteePolicy::view_any, ()).await?;

            rows(actions::committees::list(&filters.query(viewer), page).await?)
        }
        "committees_get" => {
            record(actions::committees::open_record(user, Some(taken_id(&mut arguments, "id")?)).await?)
        }
        "kpis_list" => {
            // The page takes one it cannot read as no filter, which here would answer with every KPI.
            for name in ["objective_id", "owner_id"] {
                let given = arguments
                    .get(name)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                if given.is_some() && Named::parse(given).is_none() {
                    return Err(invalid(format!("{name}: must be an id or `none`.")));
                }
            }
            let (filters, page) = listing::<KpiFilters>(arguments).await?;
            user.authorize(KpiPolicy::view_any, ()).await?;

            rows(actions::kpis::list(&filters.query(viewer), page).await?)
        }
        "kpis_get" => record(actions::kpis::open_record(user, Some(taken_id(&mut arguments, "id")?)).await?),
        "people_list" => {
            let (filters, page) = listing::<PersonFilters>(arguments).await?;
            user.authorize(PersonPolicy::view_any, ()).await?;

            rows(actions::people::list(&filters.query(viewer), page).await?)
        }
        "people_get" => record(actions::people::open_record(user, Some(taken_id(&mut arguments, "id")?)).await?),
        "tasks_create" => {
            let task = actions::tasks::add(user, checked(given(arguments)).await?).await?;

            Ok(saved(task.id, task.revision))
        }
        "tasks_update" => {
            let task = opened_task(user, taken_id(&mut arguments, "id")?).await?;
            let input: EditTask = checked(arguments).await?;
            let revision = input.revision;
            actions::tasks::change(user, &task, input).await?;

            Ok(saved(task.id, revision + 1))
        }
        "tasks_complete" => {
            let task = opened_task(user, taken_id(&mut arguments, "id")?).await?;
            let AtRevision { revision } = checked(arguments).await?;

            match actions::tasks::complete_for(user, &task, revision, str::uuid7(), false).await? {
                Completion::Done => Ok(saved(task.id, revision + 1)),
                Completion::Stale => Err(ToolError::Refused(Refusal::new("conflict", explained("conflict")))),
                Completion::OpenSubtasks(open) => Err(invalid(format!(
                    "{open} of its subtasks are open. Complete them first."
                ))),
            }
        }
        "tasks_reopen" => {
            let task = opened_task(user, taken_id(&mut arguments, "id")?).await?;
            let AtRevision { revision } = checked(arguments).await?;
            actions::tasks::reopen_for(user, &task, revision).await?;

            Ok(saved(task.id, revision + 1))
        }
        "notes_create" => {
            let note = actions::notes::add(user, checked(given(arguments)).await?).await?;

            Ok(saved(note.id, note.revision))
        }
        "notes_update" => {
            let note = Note::find_or_fail(taken_id(&mut arguments, "id")?).await?;
            user.authorize(NotePolicy::view, &note).await?;
            let revision = actions::notes::change(user, &note, checked(arguments).await?).await?;

            Ok(saved(note.id, revision))
        }
        "kpi_readings_add" => {
            let kpi = Kpi::find_or_fail(taken_id(&mut arguments, "kpi_id")?).await?;
            user.authorize(KpiPolicy::view, &kpi).await?;
            let mut input: NewReading = checked(arguments).await?;
            input.overwrite = false;
            actions::kpis::record_reading(user, &kpi, input).await?;

            Ok(json!({"saved": true}))
        }
        "comments_add" => {
            actions::comments::add(user, checked(arguments).await?).await?;

            Ok(json!({"saved": true}))
        }
        name => Err(laravel::Error::msg(format!("The tool {name} has no code")).into()),
    }
}

/// The page's own struct and rules, but where a page ignores a filter it cannot read, Claude is told.
async fn parsed<T: DeserializeOwned + Validate + Sync>(arguments: Map<String, Value>) -> Result<T, ToolError> {
    let fields: Map<String, Value> = arguments
        .into_iter()
        .map(|(argument, value)| {
            let field = RENAMED.iter().find(|(name, _)| *name == argument);

            (field.map_or(argument, |(_, field)| (*field).to_owned()), value)
        })
        .collect();

    checked(fields).await
}

/// The rules of the page's own form. Who may do it is for the policies.
async fn checked<T: DeserializeOwned + Validate + Sync>(fields: Map<String, Value>) -> Result<T, ToolError> {
    let fields: Map<String, Value> = fields
        .into_iter()
        .map(|(name, value)| {
            let value = cleaned(value, name != "content");

            (name, value)
        })
        .collect();
    let input: T = serde_path_to_error::deserialize(Value::Object(fields)).map_err(|error| {
        let (path, problem) = (error.path().to_string(), error.inner().to_string());
        let missing = problem
            .strip_prefix("missing field `")
            .and_then(|rest| rest.split('`').next());
        let field = argument_of(missing.unwrap_or(&path));

        if missing.is_some() || problem.starts_with("invalid type: null") {
            invalid(format!("{field}: The {field} field is required."))
        } else if field == "." {
            invalid(problem)
        } else {
            invalid(format!("{field}: {problem}"))
        }
    })?;
    input.validate().await?;

    Ok(input)
}

/// What the framework does to a form before it is checked: text is trimmed, except a note's (`app.rs`),
/// and empty text is null.
fn cleaned(value: Value, trims: bool) -> Value {
    match value {
        Value::String(text) => match if trims { text.trim() } else { text.as_str() } {
            "" => Value::Null,
            text => text.into(),
        },
        Value::Array(items) => items.into_iter().map(|item| cleaned(item, trims)).collect(),
        value => value,
    }
}

/// For a new record, null, empty and not given are the same.
fn given(mut arguments: Map<String, Value>) -> Map<String, Value> {
    arguments.retain(|_, value| !cleaned(value.clone(), true).is_null());

    arguments
}

fn taken_id(arguments: &mut Map<String, Value>, name: &str) -> Result<Uuid, ToolError> {
    arguments
        .remove(name)
        .as_ref()
        .and_then(Value::as_str)
        .and_then(|id| id.parse().ok())
        .ok_or_else(|| invalid(format!("{name}: must be a record's id.")))
}

async fn opened_task(user: &User, id: Uuid) -> Result<Task, ToolError> {
    let task = Task::find_or_fail(id).await?;
    user.authorize(TaskPolicy::view, &task).await?;

    Ok(task)
}

/// Enough to make the next change; the rest is a `_get` away. MCP-B19: the revision is worked out from
/// the one Claude sent. One read back could be someone else's, whose text Claude has not seen.
fn saved(id: Uuid, revision: i64) -> Value {
    json!({"id": id, "revision": revision})
}

async fn listing<T: DeserializeOwned + Validate + Sync>(
    mut arguments: Map<String, Value>,
) -> Result<(T, Option<u64>), ToolError> {
    let page = match arguments.remove("page") {
        None | Some(Value::Null) => 1,
        Some(page) => page
            .as_u64()
            .filter(|page| *page <= u64::from(u32::MAX))
            .filter(|page| *page > 0)
            .ok_or_else(|| invalid("page: must be a whole number from 1."))?,
    };

    Ok((parsed(arguments).await?, Some(page)))
}

/// MCP-B17: a record the member may not see is answered as one that does not exist.
fn record(found: Option<impl Serialize>) -> Result<Value, ToolError> {
    match found {
        Some(record) => shown(record),
        None => Err(not_found()),
    }
}

fn rows<T: Serialize>(page: Paginator<T>) -> Result<Value, ToolError> {
    let (total, current, last) = (page.total(), page.current_page(), page.last_page());

    Ok(json!({
        "items": shown(page.into_items())?,
        "page": current,
        "last_page": last,
        "total": total,
    }))
}

fn shown(value: impl Serialize) -> Result<Value, ToolError> {
    let mut value = serde_json::to_value(value).map_err(laravel::Error::from)?;
    trim(&mut value);

    Ok(value)
}

fn trim(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            fields.retain(|name, _| !PAGE_ONLY.contains(&name.as_str()));
            fields.values_mut().for_each(trim);
        }
        Value::Array(items) => items.iter_mut().for_each(trim),
        _ => {}
    }
}
