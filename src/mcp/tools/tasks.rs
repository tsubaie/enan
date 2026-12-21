use laravel::auth::Authorizable;
use laravel::str::{self, Uuid};
use laravel::time::civil::Date;
use laravel::validation::Sometimes;
use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actions::{committees, tasks};
use crate::config::mcp::McpDomain;
use crate::mcp::McpRequestContext;
use crate::mcp::approvals::{AffectedVersion, ApprovalReviewPayload, ApprovalSpec};
use crate::mcp::cursors::{paginate_slice, parse_limit};
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::receipts::{canonical_json_digest, run_db_write};
use crate::mcp::registry::{ToolScopeTier, ToolSpec};
use crate::mcp::schema::{
    ack_schema, batch_schema, bool_s, choice_s, date_s, enum_s, ids_s, int_s, link_s, list_schema, nested_object,
    nullable, object_schema, one_of, page_of_val, page_props, patch_object, removed_schema, saved_schema, str_s,
    text_s, time_s, title_s, uuid_s,
};
use crate::mcp::tools::common::{
    MAX_TEXT_CHARS, ack_json, batch_json, check_detail_cursor, decode_strict, ensure_nonempty_patch,
    extract_routing_uuid, normalize_opt_string, normalize_patch_opt_string, normalize_patch_title, normalize_title,
    parse_request_id, removed_json, saved_json, validate_ids,
};
use crate::models::{Committee, CommitteePolicy, Note, NotePolicy, Person, Task, TaskPolicy, TaskPriority, TaskStatus};
use crate::support::tasks::{TaskSort, TaskView};

const TASK_VIEWS: &[&str] = &[
    "inbox",
    "next",
    "waiting",
    "someday",
    "today",
    "overdue",
    "upcoming",
    "snoozed",
    "completed",
    "closed",
    "trash",
    "all",
];

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "tasks_list",
            title: "List tasks",
            description: "List tasks and view counts under the caller's visibility scope and optional filters.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: list_in,
            output_schema: || list_schema(task_or_limited_schema(), TASK_VIEWS),
            handler: |ctx, args| Box::pin(handle_list(ctx, args)),
        },
        ToolSpec {
            name: "tasks_get",
            title: "Get task detail",
            description: "Get one task with rights and paginated subtasks (or only one requested section when paginating).",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: get_in,
            output_schema: get_out,
            handler: |ctx, args| Box::pin(handle_get(ctx, args)),
        },
        ToolSpec {
            name: "tasks_create",
            title: "Create task",
            description: "Create a top-level task or a subtask under a live top-level parent task.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: create_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_create(ctx, args)),
        },
        ToolSpec {
            name: "tasks_update",
            title: "Update task",
            description: "Patch one or more fields of an open task at the expected revision.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: update_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_update(ctx, args)),
        },
        ToolSpec {
            name: "tasks_complete",
            title: "Complete task",
            description: "Complete an open task. Refuses if open subtasks remain unless force=true (which requires browser approval).",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: complete_in,
            output_schema: removed_schema,
            handler: |ctx, args| Box::pin(handle_complete(ctx, args)),
        },
        ToolSpec {
            name: "tasks_undo_completion",
            title: "Undo task completion",
            description: "Undo a completion operation using the server-issued completion op UUID.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: undo_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_undo_completion(ctx, args)),
        },
        ToolSpec {
            name: "tasks_reopen",
            title: "Reopen completed task",
            description: "Reopen a completed task to next_action at the expected revision.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: version_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_reopen(ctx, args)),
        },
        ToolSpec {
            name: "tasks_close",
            title: "Close task",
            description: "Close an open top-level task without completing it.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: version_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_close(ctx, args)),
        },
        ToolSpec {
            name: "tasks_reopen_closed",
            title: "Reopen closed task",
            description: "Reopen a closed top-level task to next_action.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: version_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_reopen_closed(ctx, args)),
        },
        ToolSpec {
            name: "tasks_snooze",
            title: "Snooze task",
            description: "Snooze an open top-level task until a future date in the workspace calendar.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: snooze_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_snooze(ctx, args)),
        },
        ToolSpec {
            name: "tasks_unsnooze",
            title: "Unsnooze task",
            description: "Clear snooze on an open top-level task.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: version_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_unsnooze(ctx, args)),
        },
        ToolSpec {
            name: "tasks_promote",
            title: "Promote subtask",
            description: "Promote a live subtask to a top-level task.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: version_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_promote(ctx, args)),
        },
        ToolSpec {
            name: "tasks_reorder_subtasks",
            title: "Reorder subtasks",
            description: "Reorder live subtasks under a parent task (requires browser approval).",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: reorder_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_reorder_subtasks(ctx, args)),
        },
        ToolSpec {
            name: "tasks_group",
            title: "Group tasks",
            description: "Group 2 to 200 editable top-level tasks under a new parent task (requires browser approval).",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: group_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_group(ctx, args)),
        },
        ToolSpec {
            name: "tasks_delete",
            title: "Move task to trash",
            description: "Soft-delete a task and its live subtasks with a fresh server op UUID (requires browser approval).",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: delete_in,
            output_schema: removed_schema,
            handler: |ctx, args| Box::pin(handle_delete(ctx, args)),
        },
        ToolSpec {
            name: "tasks_restore",
            title: "Restore task from trash",
            description: "Restore a soft-deleted task using its revision and original deletion op UUID.",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: restore_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_restore(ctx, args)),
        },
        ToolSpec {
            name: "tasks_delete_many",
            title: "Move multiple tasks to trash",
            description: "Soft-delete up to 200 editable tasks under one server op UUID (requires browser approval).",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: delete_many_in,
            output_schema: batch_schema,
            handler: |ctx, args| Box::pin(handle_delete_many(ctx, args)),
        },
        ToolSpec {
            name: "tasks_restore_operation",
            title: "Restore task deletion batch",
            description: "Restore all editable tasks trashed under one op UUID (requires browser approval).",
            domain: McpDomain::Tasks,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: restore_op_in,
            output_schema: batch_schema,
            handler: |ctx, args| Box::pin(handle_restore_operation(ctx, args)),
        },
    ]
}

pub fn project_task_row(ctx: &McpRequestContext, row: tasks::TaskRow) -> Value {
    if row.subtask_only {
        return json!({
            "id": row.id,
            "title": row.title,
            "subtask_only": true,
        });
    }

    let owner = if ctx.allows_domain(McpDomain::People) {
        row.owner.map(|o| json!({ "id": o.id, "name": o.name }))
    } else {
        None
    };
    let committee = if ctx.allows_domain(McpDomain::Committees) {
        row.committee.map(|c| json!({ "id": c.id, "name": c.name }))
    } else {
        None
    };
    let source_note = if ctx.allows_domain(McpDomain::Notes) {
        row.source_note.map(|n| json!({ "id": n.id, "title": n.title }))
    } else {
        None
    };

    json!({
        "id": row.id,
        "revision": row.revision,
        "title": row.title,
        "subtask_only": false,
        "status": row.status,
        "priority": row.priority,
        "due_date": row.due_date.map(|d| d.to_string()),
        "snoozed_until": row.snoozed_until.map(|d| d.to_string()),
        "owner": owner,
        "committee": committee,
        "source_note": source_note,
    })
}

fn project_subtask(ctx: &McpRequestContext, sub: tasks::Subtask) -> Value {
    let mut base = project_task_row(ctx, sub.row);
    if let Some(obj) = base.as_object_mut() {
        obj.insert("can_edit".to_owned(), json!(sub.can_edit));
        obj.insert("can_delete".to_owned(), json!(sub.can_delete));
        obj.insert("deleted_op_id".to_owned(), json!(sub.deleted_op_id));
    }
    base
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    cursor: Option<String>,
    limit: Option<i64>,
    view: Option<TaskView>,
    q: Option<String>,
    sort: Option<TaskSort>,
    priority: Option<TaskPriority>,
    due: Option<Date>,
    owner: Option<Uuid>,
    committee: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetArgs {
    #[serde(rename = "id")]
    _id: Uuid,
    cursor: Option<String>,
    limit: Option<i64>,
    section: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    request_id: String,
    title: String,
    description: Option<String>,
    #[serde(default)]
    status: TaskStatus,
    priority: Option<TaskPriority>,
    due_date: Option<Date>,
    owner_id: Option<Uuid>,
    committee_id: Option<Uuid>,
    parent_id: Option<Uuid>,
    source_note_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskPatch {
    #[serde(default)]
    title: Sometimes<String>,
    #[serde(default)]
    description: Sometimes<Option<String>>,
    #[serde(default)]
    status: Sometimes<TaskStatus>,
    #[serde(default)]
    priority: Sometimes<Option<TaskPriority>>,
    #[serde(default)]
    due_date: Sometimes<Option<Date>>,
    #[serde(default)]
    owner_id: Sometimes<Option<Uuid>>,
    #[serde(default)]
    committee_id: Sometimes<Option<Uuid>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    changes: TaskPatch,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CompleteArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    #[serde(default)]
    force: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UndoArgs {
    request_id: String,
    id: Uuid,
    op: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VersionArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SnoozeArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    until: Date,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReorderArgs {
    request_id: String,
    parent_id: Uuid,
    ids: Vec<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupArgs {
    request_id: String,
    ids: Vec<Uuid>,
    title: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    op: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteManyArgs {
    request_id: String,
    ids: Vec<Uuid>,
    reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreOpArgs {
    request_id: String,
    op: Uuid,
}

async fn load_visible_task(ctx: &McpRequestContext, id: Uuid) -> ToolResult<Task> {
    let Some(task) = Task::find(id)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(TaskPolicy::view, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::not_found(&ctx.trace_id));
    }
    Ok(task)
}

async fn handle_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: ListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let view = match input.view {
        Some(v) => v,
        None => tasks::default_view(viewer)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?,
    };

    let query = tasks::TaskQuery {
        view,
        search: input.q.clone(),
        sort: input.sort,
        priority: input.priority,
        due: input.due,
        owner: input.owner,
        committee: input.committee,
        viewer,
    };

    let counts = tasks::counts(&query)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let all_rows = tasks::list_page(&query, 500)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_items();

    let items: Vec<Value> = all_rows.into_iter().map(|row| project_task_row(&ctx, row)).collect();
    let filters = json!({
        "view": view,
        "q": input.q,
        "sort": input.sort,
        "priority": input.priority,
        "due": input.due.map(|d| d.to_string()),
        "owner": input.owner,
        "committee": input.committee,
    });
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "tasks_list",
        None,
        None,
        &filters,
        items,
        (input.cursor.as_deref(), limit),
    )?;

    Ok(json!({
        "items": page,
        "next_cursor": next_cursor,
        "counts": counts,
    }))
}

async fn handle_get(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;

    let input: GetArgs = decode_strict(args, &ctx.trace_id)?;
    check_detail_cursor(input.cursor.as_deref(), input.section.as_deref(), &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;

    if let Some(sec) = input.section.as_deref()
        && !matches!(sec, "subtasks" | "deleted_subtasks")
    {
        return Err(ToolError::validation(&ctx.trace_id, "section", "invalid_section"));
    }

    let can_comment = ctx
        .user
        .can(TaskPolicy::comment, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let detail = tasks::detail(task, &ctx.user, can_comment)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let is_subtask_only = detail.row.subtask_only;
    let description = detail.row.description.clone();
    let base = project_task_row(&ctx, detail.row);

    let (subtasks_items, deleted_items) = (
        detail
            .subtasks
            .into_iter()
            .map(|s| project_subtask(&ctx, s))
            .collect::<Vec<_>>(),
        detail
            .deleted_subtasks
            .into_iter()
            .map(|s| project_subtask(&ctx, s))
            .collect::<Vec<_>>(),
    );

    if is_subtask_only {
        if input.section.as_deref() == Some("deleted_subtasks") {
            return Err(ToolError::forbidden(
                &ctx.trace_id,
                "Deleted subtasks are not visible on subtask-only parents.",
            ));
        }
        let (page, next_cursor) = paginate_slice(
            &ctx,
            "tasks_get",
            Some(id),
            Some("subtasks"),
            &json!({}),
            subtasks_items,
            (input.cursor.as_deref(), limit),
        )?;
        let mut obj = base.as_object().cloned().unwrap_or_default();
        obj.insert(
            "subtasks".to_owned(),
            json!({ "items": page, "next_cursor": next_cursor }),
        );
        return Ok(Value::Object(obj));
    }

    let mut obj = base.as_object().cloned().unwrap_or_default();
    obj.insert("description".to_owned(), json!(description));
    obj.insert("deleted_at".to_owned(), json!(detail.deleted_at));
    obj.insert("deleted_op_id".to_owned(), json!(detail.deleted_op_id));
    obj.insert("can_edit".to_owned(), json!(detail.can_edit));
    obj.insert("can_delete".to_owned(), json!(detail.can_delete));
    obj.insert("can_comment".to_owned(), json!(detail.can_comment));

    match input.section.as_deref() {
        None => {
            let (sub_page, sub_next) = paginate_slice(
                &ctx,
                "tasks_get",
                Some(id),
                Some("subtasks"),
                &json!({}),
                subtasks_items,
                (None, limit),
            )?;
            let (del_page, del_next) = paginate_slice(
                &ctx,
                "tasks_get",
                Some(id),
                Some("deleted_subtasks"),
                &json!({}),
                deleted_items,
                (None, limit),
            )?;
            obj.insert(
                "subtasks".to_owned(),
                json!({ "items": sub_page, "next_cursor": sub_next }),
            );
            obj.insert(
                "deleted_subtasks".to_owned(),
                json!({ "items": del_page, "next_cursor": del_next }),
            );
        }
        Some("subtasks") => {
            let (sub_page, sub_next) = paginate_slice(
                &ctx,
                "tasks_get",
                Some(id),
                Some("subtasks"),
                &json!({}),
                subtasks_items,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert(
                "subtasks".to_owned(),
                json!({ "items": sub_page, "next_cursor": sub_next }),
            );
        }
        Some("deleted_subtasks") => {
            let (del_page, del_next) = paginate_slice(
                &ctx,
                "tasks_get",
                Some(id),
                Some("deleted_subtasks"),
                &json!({}),
                deleted_items,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert(
                "deleted_subtasks".to_owned(),
                json!({ "items": del_page, "next_cursor": del_next }),
            );
        }
        _ => {}
    }

    Ok(Value::Object(obj))
}

async fn handle_create(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(TaskPolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Task creation is forbidden."));
    }

    // Stage 1: verify referenced parent/committee/source_note existence & visibility BEFORE decoding other fields.
    if let Some(parent_id) = args
        .get("parent_id")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<Uuid>().ok())
    {
        let parent = load_visible_task(&ctx, parent_id).await?;
        if !ctx
            .user
            .can(TaskPolicy::work, &parent)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            return Err(ToolError::forbidden(
                &ctx.trace_id,
                "Cannot add subtasks to this parent task.",
            ));
        }
    }

    let input: CreateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let title = normalize_title(&input.title, "title", &ctx.trace_id)?;
    let description = normalize_opt_string(input.description, "description", MAX_TEXT_CHARS, &ctx.trace_id)?;

    if input.status.is_finished() {
        return Err(ToolError::validation(&ctx.trace_id, "status", "invalid_status"));
    }

    if let Some(owner_id) = input.owner_id {
        if !ctx.allows_domain(McpDomain::People) {
            return Err(ToolError::forbidden(&ctx.trace_id, "People domain is excluded."));
        }
        let ok = Person::query()
            .filter(Person::id.eq(owner_id) & Person::assignable())
            .exists()
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::validation(&ctx.trace_id, "owner_id", "not_assignable"));
        }
    }

    if let Some(committee_id) = input.committee_id {
        if !ctx.allows_domain(McpDomain::Committees) {
            return Err(ToolError::forbidden(&ctx.trace_id, "Committees domain is excluded."));
        }
        let Some(committee) = Committee::find(committee_id)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        else {
            return Err(ToolError::not_found(&ctx.trace_id));
        };
        if !ctx
            .user
            .can(CommitteePolicy::view, &committee)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            return Err(ToolError::not_found(&ctx.trace_id));
        }
        if !committees::takes_work(Some(&Some(committee_id)), None)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            return Err(ToolError::validation(&ctx.trace_id, "committee_id", "archived"));
        }
    }

    if let Some(note_id) = input.source_note_id {
        if !ctx.allows_domain(McpDomain::Notes) {
            return Err(ToolError::forbidden(&ctx.trace_id, "Notes domain is excluded."));
        }
        let Some(note) = Note::first_where(Note::id.eq(note_id) & Note::live())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        else {
            return Err(ToolError::not_found(&ctx.trace_id));
        };
        if !ctx
            .user
            .can(NotePolicy::view, &note)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            return Err(ToolError::not_found(&ctx.trace_id));
        }
        if !ctx
            .user
            .can(NotePolicy::update, &note)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            return Err(ToolError::forbidden(
                &ctx.trace_id,
                "Cannot link tasks to a note you cannot edit.",
            ));
        }
    }

    let digest = canonical_json_digest(&json!({
        "title": &title,
        "description": &description,
        "status": input.status,
        "priority": input.priority,
        "due_date": input.due_date.map(|d| d.to_string()),
        "owner_id": input.owner_id,
        "committee_id": input.committee_id,
        "parent_id": input.parent_id,
        "source_note_id": input.source_note_id,
    }));

    let new_task = tasks::NewTask {
        title,
        description,
        status: input.status,
        priority: input.priority,
        due_date: input.due_date,
        parent_id: input.parent_id,
        owner_id: input.owner_id,
        committee_id: input.committee_id,
        source_note_id: input.source_note_id,
    };

    run_db_write(&ctx, "tasks_create", request_id, &digest, None, || async {
        match tasks::create(&ctx.user, new_task.clone())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            Some(created) => Ok(saved_json(request_id, created.id, created.revision)),
            None => Err(ToolError::rule_violation(
                &ctx.trace_id,
                "Parent task cannot accept subtasks.",
            )),
        }
    })
    .await
}

async fn handle_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    // Stage 1: load & authorize visibility BEFORE decoding `changes` so hidden ID + invalid patch -> `not_found`.
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;

    if !ctx
        .user
        .can(TaskPolicy::update, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot edit this task."));
    }

    ensure_nonempty_patch(&args, &ctx.trace_id)?;
    let input: UpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;

    let title = normalize_patch_title(input.changes.title, "title", &ctx.trace_id)?;
    let description =
        normalize_patch_opt_string(input.changes.description, "description", MAX_TEXT_CHARS, &ctx.trace_id)?;

    if input.changes.status.present().is_some_and(|s| s.is_finished()) {
        return Err(ToolError::validation(&ctx.trace_id, "status", "use_complete_or_close"));
    }

    if let Some(Some(owner_id)) = input.changes.owner_id.present() {
        if !ctx.allows_domain(McpDomain::People) {
            return Err(ToolError::forbidden(&ctx.trace_id, "People domain is excluded."));
        }
        let ok = Person::query()
            .filter(Person::id.eq(*owner_id) & Person::assignable())
            .exists()
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::validation(&ctx.trace_id, "owner_id", "not_assignable"));
        }
    }

    if let Some(Some(committee_id)) = input.changes.committee_id.present() {
        if !ctx.allows_domain(McpDomain::Committees) {
            return Err(ToolError::forbidden(&ctx.trace_id, "Committees domain is excluded."));
        }
        let Some(committee) = Committee::find(*committee_id)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        else {
            return Err(ToolError::not_found(&ctx.trace_id));
        };
        if !ctx
            .user
            .can(CommitteePolicy::view, &committee)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            return Err(ToolError::not_found(&ctx.trace_id));
        }
        if !committees::takes_work(Some(&Some(*committee_id)), task.committee_id)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            return Err(ToolError::validation(&ctx.trace_id, "committee_id", "archived"));
        }
    }

    let mut norm_changes = Map::new();
    if let Sometimes::Present(v) = &title {
        norm_changes.insert("title".to_owned(), json!(v));
    }
    if let Sometimes::Present(v) = &description {
        norm_changes.insert("description".to_owned(), json!(v));
    }
    if let Sometimes::Present(v) = &input.changes.status {
        norm_changes.insert("status".to_owned(), json!(v));
    }
    if let Sometimes::Present(v) = &input.changes.priority {
        norm_changes.insert("priority".to_owned(), json!(v));
    }
    if let Sometimes::Present(v) = &input.changes.due_date {
        norm_changes.insert("due_date".to_owned(), json!(v.map(|d| d.to_string())));
    }
    if let Sometimes::Present(v) = &input.changes.owner_id {
        norm_changes.insert("owner_id".to_owned(), json!(v));
    }
    if let Sometimes::Present(v) = &input.changes.committee_id {
        norm_changes.insert("committee_id".to_owned(), json!(v));
    }
    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "changes": norm_changes,
    }));

    let edit = tasks::EditTask {
        revision: input.revision,
        title,
        description,
        status: input.changes.status,
        priority: input.changes.priority,
        due_date: input.changes.due_date,
        owner_id: input.changes.owner_id,
        committee_id: input.changes.committee_id,
    };

    run_db_write(&ctx, "tasks_update", request_id, &digest, None, || async {
        match tasks::update(&ctx.user, &task, edit)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Write::Done => Ok(saved_json(request_id, task.id, input.revision + 1)),
            tasks::Write::Stale => Err(ToolError::conflict(&ctx.trace_id, "Task revision is stale.")),
            tasks::Write::Refused => Err(ToolError::rule_violation(&ctx.trace_id, "Task update was refused.")),
        }
    })
    .await
}

async fn handle_complete(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;
    if !ctx
        .user
        .can(TaskPolicy::work, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot complete this task."));
    }

    let input: CompleteArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "force": input.force,
    }));

    let approval = if input.force {
        Some(ApprovalSpec {
            affected_versions: vec![AffectedVersion {
                kind: "task".to_owned(),
                id: task.id,
                revision: task.revision,
            }],
            review: ApprovalReviewPayload {
                tool: "tasks_complete".to_owned(),
                title: "Force-complete task with open subtasks".to_owned(),
                summary: format!("Force-complete \"{}\" and all of its open subtasks", task.title),
                effects: vec!["Marks the parent task and every open subtask as completed.".to_owned()],
                browser_executes: false,
                user_create: None,
            },
        })
    } else {
        None
    };

    run_db_write(&ctx, "tasks_complete", request_id, &digest, approval, || async {
        let op = str::uuid7();
        match tasks::complete(&ctx.user, &task, input.revision, op, input.force)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Completion::Done => Ok(removed_json(request_id, task.id, input.revision + 1, op)),
            tasks::Completion::Stale => Err(ToolError::conflict(&ctx.trace_id, "Task revision is stale.")),
            tasks::Completion::OpenSubtasks(count) => Err(ToolError::open_subtasks(&ctx.trace_id, count)),
        }
    })
    .await
}

async fn handle_undo_completion(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;
    if !ctx
        .user
        .can(TaskPolicy::work, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot undo completion on this task.",
        ));
    }

    let input: UndoArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "op": input.op }));

    run_db_write(&ctx, "tasks_undo_completion", request_id, &digest, None, || async {
        match tasks::undo_returning_revision(&ctx.user, &task, input.op)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            Ok(rev) => Ok(saved_json(request_id, task.id, rev)),
            Err(_) => Err(ToolError::conflict(
                &ctx.trace_id,
                "Completion operation cannot be undone.",
            )),
        }
    })
    .await
}

async fn handle_reopen(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;
    if !ctx
        .user
        .can(TaskPolicy::work, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot reopen this task."));
    }

    let input: VersionArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    run_db_write(&ctx, "tasks_reopen", request_id, &digest, None, || async {
        match tasks::reopen(&ctx.user, &task, input.revision)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Write::Done => Ok(saved_json(request_id, task.id, input.revision + 1)),
            _ => Err(ToolError::conflict(&ctx.trace_id, "Task revision or status is stale.")),
        }
    })
    .await
}

async fn handle_close(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;
    if !ctx
        .user
        .can(TaskPolicy::update, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot close this task."));
    }

    let input: VersionArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    run_db_write(&ctx, "tasks_close", request_id, &digest, None, || async {
        match tasks::close(&ctx.user, &task, input.revision)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Write::Done => Ok(saved_json(request_id, task.id, input.revision + 1)),
            tasks::Write::Stale => Err(ToolError::conflict(&ctx.trace_id, "Task revision is stale.")),
            tasks::Write::Refused => Err(ToolError::rule_violation(&ctx.trace_id, "Subtasks cannot be closed.")),
        }
    })
    .await
}

async fn handle_reopen_closed(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;
    if !ctx
        .user
        .can(TaskPolicy::update, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot reopen this closed task.",
        ));
    }

    let input: VersionArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    run_db_write(&ctx, "tasks_reopen_closed", request_id, &digest, None, || async {
        match tasks::reopen_closed(&ctx.user, &task, input.revision)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Write::Done => Ok(saved_json(request_id, task.id, input.revision + 1)),
            _ => Err(ToolError::conflict(&ctx.trace_id, "Task revision or status is stale.")),
        }
    })
    .await
}

async fn handle_snooze(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;
    if !ctx
        .user
        .can(TaskPolicy::update, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot snooze this task."));
    }

    let input: SnoozeArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "until": input.until.to_string(),
    }));

    run_db_write(&ctx, "tasks_snooze", request_id, &digest, None, || async {
        match tasks::snooze(&ctx.user, &task, input.revision, input.until)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Write::Done => Ok(saved_json(request_id, task.id, input.revision + 1)),
            tasks::Write::Stale => Err(ToolError::conflict(&ctx.trace_id, "Task revision is stale.")),
            tasks::Write::Refused => Err(ToolError::rule_violation(
                &ctx.trace_id,
                "Snooze date must be after today on an open top-level task.",
            )),
        }
    })
    .await
}

async fn handle_unsnooze(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;
    if !ctx
        .user
        .can(TaskPolicy::update, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot unsnooze this task."));
    }

    let input: VersionArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    run_db_write(&ctx, "tasks_unsnooze", request_id, &digest, None, || async {
        match tasks::unsnooze(&ctx.user, &task, input.revision)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Write::Done => {
                let rev = Task::find(task.id)
                    .await
                    .ok()
                    .flatten()
                    .map(|t| t.revision)
                    .unwrap_or(input.revision);
                Ok(saved_json(request_id, task.id, rev))
            }
            _ => Err(ToolError::conflict(&ctx.trace_id, "Task revision is stale.")),
        }
    })
    .await
}

async fn handle_promote(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;
    if !ctx
        .user
        .can(TaskPolicy::update, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot promote this task."));
    }

    let input: VersionArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    run_db_write(&ctx, "tasks_promote", request_id, &digest, None, || async {
        match tasks::promote(&ctx.user, &task, input.revision)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Write::Done => Ok(saved_json(request_id, task.id, input.revision + 1)),
            _ => Err(ToolError::conflict(
                &ctx.trace_id,
                "Subtask revision or state is stale.",
            )),
        }
    })
    .await
}

async fn handle_reorder_subtasks(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let parent_id = extract_routing_uuid(&args, "parent_id", &ctx.trace_id)?;
    let parent = load_visible_task(&ctx, parent_id).await?;
    if !ctx
        .user
        .can(TaskPolicy::work, &parent)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot reorder subtasks on this task.",
        ));
    }

    let input: ReorderArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    validate_ids(&input.ids, 1, 200, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "parent_id": input.parent_id, "ids": &input.ids }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "task".to_owned(),
            id: parent.id,
            revision: parent.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "tasks_reorder_subtasks".to_owned(),
            title: "Reorder subtasks".to_owned(),
            summary: format!("Reorder {} subtask(s) under \"{}\"", input.ids.len(), parent.title),
            effects: vec!["Changes the subtask display order under this parent task.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "tasks_reorder_subtasks",
        request_id,
        &digest,
        Some(approval),
        || async {
            match tasks::reorder(&ctx.user, &parent, &input.ids)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                tasks::Write::Done => Ok(ack_json(request_id)),
                _ => Err(ToolError::conflict(
                    &ctx.trace_id,
                    "Subtask list does not match current live subtasks.",
                )),
            }
        },
    )
    .await
}

async fn handle_group(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(TaskPolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Task grouping is forbidden."));
    }

    let input: GroupArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    validate_ids(&input.ids, 2, 200, &ctx.trace_id)?;
    let title = normalize_title(&input.title, "title", &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "ids": &input.ids, "title": &title }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "tasks_group".to_owned(),
            title: "Group tasks under new parent".to_owned(),
            summary: format!("Group {} task(s) under new parent \"{title}\"", input.ids.len()),
            effects: vec!["Creates a new parent task and moves the selected editable tasks beneath it.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "tasks_group", request_id, &digest, Some(approval), || async {
        match tasks::group(&ctx.user, title.clone(), &input.ids)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Grouping::Done(parent_id) => Ok(saved_json(request_id, parent_id, 1)),
            tasks::Grouping::Refused(_) => Err(ToolError::rule_violation(
                &ctx.trace_id,
                "Selected tasks cannot be grouped (must be live editable top-level tasks without subtasks).",
            )),
        }
    })
    .await
}

async fn handle_delete(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;
    if !ctx
        .user
        .can(TaskPolicy::delete, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot delete this task."));
    }

    let input: DeleteArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let reason = normalize_opt_string(input.reason, "reason", 1_000, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "reason": &reason,
    }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "task".to_owned(),
            id: task.id,
            revision: task.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "tasks_delete".to_owned(),
            title: "Move task to trash".to_owned(),
            summary: format!("Move task \"{}\" to trash", task.title),
            effects: vec!["Moves the task and any live subtasks to trash (reversible via restore).".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "tasks_delete", request_id, &digest, Some(approval), || async {
        let op = str::uuid7();
        match tasks::delete(&ctx.user, &task, input.revision, op, reason.clone())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Write::Done => Ok(removed_json(request_id, task.id, input.revision + 1, op)),
            _ => Err(ToolError::conflict(&ctx.trace_id, "Task revision is stale.")),
        }
    })
    .await
}

async fn handle_restore(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let task = load_visible_task(&ctx, id).await?;
    if !ctx
        .user
        .can(TaskPolicy::restore, &task)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot restore this task."));
    }

    let input: RestoreArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "op": input.op,
    }));

    run_db_write(&ctx, "tasks_restore", request_id, &digest, None, || async {
        match tasks::restore(&ctx.user, &task, input.revision, input.op)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            tasks::Write::Done => Ok(saved_json(request_id, task.id, input.revision + 1)),
            tasks::Write::Stale => Err(ToolError::conflict(&ctx.trace_id, "Task revision or op is stale.")),
            tasks::Write::Refused => Err(ToolError::rule_violation(
                &ctx.trace_id,
                "Parent task must be restored before restoring this subtask.",
            )),
        }
    })
    .await
}

async fn handle_delete_many(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(TaskPolicy::delete_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Bulk task deletion is forbidden."));
    }

    let input: DeleteManyArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    validate_ids(&input.ids, 1, 200, &ctx.trace_id)?;
    let reason = normalize_opt_string(input.reason, "reason", 1_000, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "ids": &input.ids, "reason": &reason }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "tasks_delete_many".to_owned(),
            title: "Move multiple tasks to trash".to_owned(),
            summary: format!("Move up to {} editable task(s) to trash", input.ids.len()),
            effects: vec!["Moves only tasks you are allowed to delete (and their subtasks) to trash.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "tasks_delete_many",
        request_id,
        &digest,
        Some(approval),
        || async {
            let op = str::uuid7();
            let affected = tasks::delete_many(&ctx.user, op, &input.ids, reason.clone())
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            Ok(batch_json(request_id, affected, op))
        },
    )
    .await
}

async fn handle_restore_operation(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: RestoreOpArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "op": input.op }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "tasks_restore_operation".to_owned(),
            title: "Restore trashed task batch".to_owned(),
            summary: format!("Restore editable tasks deleted under operation {}", input.op),
            effects: vec!["Restores only trashed tasks you are allowed to edit from this batch.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "tasks_restore_operation",
        request_id,
        &digest,
        Some(approval),
        || async {
            let affected = tasks::restore_operation(&ctx.user, input.op)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            Ok(batch_json(request_id, affected, input.op))
        },
    )
    .await
}

fn task_state_s() -> Value {
    enum_s(&["inbox", "next_action", "waiting_on", "someday", "completed", "closed"])
}

fn task_open_s() -> Value {
    enum_s(&["inbox", "next_action", "waiting_on", "someday"])
}

fn priority_s() -> Value {
    enum_s(&["low", "medium", "high", "urgent"])
}

fn full_task_row_s() -> Value {
    nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("title", str_s(None, None)),
            ("subtask_only", json!({ "const": false })),
            ("status", task_state_s()),
            ("priority", nullable(priority_s())),
            ("due_date", nullable(date_s())),
            ("snoozed_until", nullable(date_s())),
            ("owner", nullable(choice_s())),
            ("committee", nullable(choice_s())),
            ("source_note", nullable(link_s())),
        ],
        &[
            "id",
            "revision",
            "title",
            "subtask_only",
            "status",
            "priority",
            "due_date",
            "snoozed_until",
            "owner",
            "committee",
            "source_note",
        ],
    )
}

fn limited_task_s() -> Value {
    nested_object(
        vec![
            ("id", uuid_s()),
            ("title", str_s(None, None)),
            ("subtask_only", json!({ "const": true })),
        ],
        &["id", "title", "subtask_only"],
    )
}

pub fn task_or_limited_schema() -> Value {
    json!({ "oneOf": [full_task_row_s(), limited_task_s()] })
}

fn list_in() -> JsonObject {
    let mut props = page_props();
    props.push(("view", enum_s(TASK_VIEWS)));
    props.push(("q", str_s(None, Some(200))));
    props.push((
        "sort",
        enum_s(&["due_date", "priority", "title", "created_at", "updated_at"]),
    ));
    props.push(("priority", priority_s()));
    props.push(("due", date_s()));
    props.push(("owner", uuid_s()));
    props.push(("committee", uuid_s()));
    object_schema(props, &[])
}

fn get_in() -> JsonObject {
    let mut props = page_props();
    props.push(("id", uuid_s()));
    props.push(("section", enum_s(&["subtasks", "deleted_subtasks"])));
    object_schema(props, &["id"])
}

fn get_out() -> JsonObject {
    let child = nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("title", str_s(None, None)),
            ("subtask_only", json!({ "const": false })),
            ("status", task_state_s()),
            ("priority", nullable(priority_s())),
            ("due_date", nullable(date_s())),
            ("snoozed_until", nullable(date_s())),
            ("owner", nullable(choice_s())),
            ("committee", nullable(choice_s())),
            ("source_note", nullable(link_s())),
            ("can_edit", bool_s()),
            ("can_delete", bool_s()),
            ("deleted_op_id", nullable(uuid_s())),
        ],
        &[
            "id",
            "revision",
            "title",
            "subtask_only",
            "status",
            "can_edit",
            "can_delete",
        ],
    );
    let full = nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("title", str_s(None, None)),
            ("subtask_only", json!({ "const": false })),
            ("status", task_state_s()),
            ("priority", nullable(priority_s())),
            ("due_date", nullable(date_s())),
            ("snoozed_until", nullable(date_s())),
            ("owner", nullable(choice_s())),
            ("committee", nullable(choice_s())),
            ("source_note", nullable(link_s())),
            ("description", nullable(text_s())),
            ("deleted_at", nullable(time_s())),
            ("deleted_op_id", nullable(uuid_s())),
            ("can_edit", bool_s()),
            ("can_delete", bool_s()),
            ("can_comment", bool_s()),
            ("subtasks", page_of_val(child.clone())),
            ("deleted_subtasks", page_of_val(child.clone())),
        ],
        &[
            "id",
            "revision",
            "title",
            "subtask_only",
            "status",
            "can_edit",
            "can_delete",
            "can_comment",
        ],
    );
    let limited = nested_object(
        vec![
            ("id", uuid_s()),
            ("title", str_s(None, None)),
            ("subtask_only", json!({ "const": true })),
            ("subtasks", page_of_val(child)),
        ],
        &["id", "title", "subtask_only", "subtasks"],
    );
    one_of(vec![full, limited])
}

fn create_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("title", title_s()),
            ("description", nullable(text_s())),
            ("status", task_open_s()),
            ("priority", nullable(priority_s())),
            ("due_date", nullable(date_s())),
            ("owner_id", nullable(uuid_s())),
            ("committee_id", nullable(uuid_s())),
            ("parent_id", nullable(uuid_s())),
            ("source_note_id", nullable(uuid_s())),
        ],
        &["request_id", "title"],
    )
}

fn update_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            (
                "changes",
                patch_object(vec![
                    ("title", title_s()),
                    ("description", nullable(text_s())),
                    ("status", task_open_s()),
                    ("priority", nullable(priority_s())),
                    ("due_date", nullable(date_s())),
                    ("owner_id", nullable(uuid_s())),
                    ("committee_id", nullable(uuid_s())),
                ]),
            ),
        ],
        &["request_id", "id", "revision", "changes"],
    )
}

fn complete_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("force", bool_s()),
        ],
        &["request_id", "id", "revision"],
    )
}

fn undo_in() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("id", uuid_s()), ("op", uuid_s())],
        &["request_id", "id", "op"],
    )
}

fn version_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
        ],
        &["request_id", "id", "revision"],
    )
}

fn snooze_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("until", date_s()),
        ],
        &["request_id", "id", "revision", "until"],
    )
}

fn reorder_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("parent_id", uuid_s()),
            ("ids", ids_s(1, 200)),
        ],
        &["request_id", "parent_id", "ids"],
    )
}

fn group_in() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("ids", ids_s(2, 200)), ("title", title_s())],
        &["request_id", "ids", "title"],
    )
}

fn delete_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("reason", nullable(str_s(None, Some(1000)))),
        ],
        &["request_id", "id", "revision"],
    )
}

fn restore_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("op", uuid_s()),
        ],
        &["request_id", "id", "revision", "op"],
    )
}

fn delete_many_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("ids", ids_s(1, 200)),
            ("reason", nullable(str_s(None, Some(1000)))),
        ],
        &["request_id", "ids"],
    )
}

fn restore_op_in() -> JsonObject {
    object_schema(vec![("request_id", uuid_s()), ("op", uuid_s())], &["request_id", "op"])
}
