use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::{Validate, ValidationError};
use rmcp::model::{Tool, ToolAnnotations};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::actions;
use crate::actions::kpis::Named;
use crate::actions::search::MIN_QUERY_LENGTH;
use crate::http::handlers::{committees, kpis, notes, people, search, tasks};
use crate::models::{
    CommitteePolicy, CommitteeScope, KpiPolicy, NotePolicy, NoteType, PersonPolicy, TaskPolicy, TaskPriority, User,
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
    fn from(error: laravel::Error) -> Self {
        Self::Failed(error)
    }
}

impl From<ValidationError> for ToolError {
    fn from(error: ValidationError) -> Self {
        match error {
            ValidationError::Invalid(errors) => {
                let messages: Vec<String> = errors
                    .errors()
                    .iter()
                    .map(|(field, messages)| format!("{}: {}", argument_of(field), messages.join(" ")))
                    .collect();

                invalid(messages.join(" "))
            }
            ValidationError::Failed(error) => Self::Failed(error),
        }
    }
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

/// MCP-B13: the tools, as Claude is told of them.
pub fn all() -> Vec<Tool> {
    let id_or_none = json!({"type": "string", "description": "An id, or `none`"});
    let text = json!({"type": "string"});

    vec![
        tool(
            "search",
            "Search tasks, notes, people, committees and KPIs by name or title.",
            json!({
                "query": {"type": "string", "description": "At least two letters"},
                "limit": {"type": "integer", "minimum": 1, "maximum": 20},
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
            "List tasks. Without a view, the member's usual one.",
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
    ]
}

/// MCP-B16: each tool is the matching page's own filters, policies and actions.
pub async fn call(tool: &Tool, user: &User, arguments: Map<String, Value>) -> Result<Value, ToolError> {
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
            let found: search::SearchQuery = parsed(arguments).await?;

            shown(found.run(user).await?)
        }
        "home_get" => {
            let mut home = shown(actions::home::summary(viewer).await?)?;
            home["today"] = json!(today()?);
            home["timezone"] = json!(timezone());

            Ok(home)
        }
        "tasks_list" => {
            let (filters, page) = listing::<tasks::TaskFilters>(arguments).await?;
            user.authorize(TaskPolicy::view_any, ()).await?;

            let default_view = actions::tasks::default_view(viewer).await?;

            rows(actions::tasks::list(&filters.query(default_view, viewer), page).await?)
        }
        "tasks_get" => record(tasks::open_record(user, Some(id_in(&arguments)?)).await?),
        "notes_list" => {
            let (filters, page) = listing::<notes::NoteFilters>(arguments).await?;
            user.authorize(NotePolicy::view_any, ()).await?;

            rows(actions::notes::list(&filters.query(viewer), page).await?)
        }
        "notes_get" => record(notes::open_record(user, Some(id_in(&arguments)?)).await?),
        "committees_list" => {
            let (filters, page) = listing::<committees::CommitteeFilters>(arguments).await?;
            user.authorize(CommitteePolicy::view_any, ()).await?;

            rows(actions::committees::list(&filters.query(viewer), page).await?)
        }
        "committees_get" => record(committees::open_record(user, Some(id_in(&arguments)?)).await?),
        "kpis_list" => {
            // The page takes one it cannot read as no filter, which here would answer with every KPI.
            for name in ["objective_id", "owner_id"] {
                let given = arguments.get(name).and_then(Value::as_str);
                if given.is_some() && Named::parse(given).is_none() {
                    return Err(invalid(format!("{name}: must be an id or `none`.")));
                }
            }
            let (filters, page) = listing::<kpis::KpiFilters>(arguments).await?;
            user.authorize(KpiPolicy::view_any, ()).await?;

            rows(actions::kpis::list(&filters.query(viewer), page).await?)
        }
        "kpis_get" => record(kpis::open_record(user, Some(id_in(&arguments)?)).await?),
        "people_list" => {
            let (filters, page) = listing::<people::PersonFilters>(arguments).await?;
            user.authorize(PersonPolicy::view_any, ()).await?;

            rows(actions::people::list(&filters.query(viewer), page).await?)
        }
        "people_get" => record(people::open_record(user, Some(id_in(&arguments)?)).await?),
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
    let input: T = serde_json::from_value(Value::Object(fields)).map_err(|error| invalid(error.to_string()))?;
    input.validate().await?;

    Ok(input)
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

fn id_in(arguments: &Map<String, Value>) -> Result<Uuid, ToolError> {
    arguments
        .get("id")
        .and_then(Value::as_str)
        .and_then(|id| id.parse().ok())
        .ok_or_else(|| invalid("id: must be a record's id."))
}

/// MCP-B17: a record the member may not see is answered as one that does not exist.
fn record(found: Option<impl Serialize>) -> Result<Value, ToolError> {
    match found {
        Some(record) => shown(record),
        None => Err(ToolError::Refused(Refusal::new(
            "not_found",
            "There is no such record, or the member may not see it.",
        ))),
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
