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
    ack_schema, bool_s, date_s, enum_s, ids_s, int_s, link_s, list_schema, nested_object, nullable, object_schema,
    page_of_schema, page_of_val, page_only_input_schema, page_props, patch_object, removed_schema, saved_schema, str_s,
    text_s, time_s, title_s, uuid_s,
};
use crate::mcp::tools::common::{
    MAX_TEXT_CHARS, ack_json, check_detail_cursor, decode_strict, ensure_nonempty_patch, extract_routing_uuid,
    normalize_opt_string, normalize_patch_opt_string, normalize_patch_title, normalize_title, parse_request_id,
    removed_json, saved_json, validate_ids,
};
use crate::models::{
    Committee, CommitteeDecision, CommitteeMember, CommitteeMemberRole, CommitteePolicy, CommitteeScope,
    CommitteeStatus, DecisionStatus, Note, NotePolicy, TaskPolicy, TaskStatus,
};
use crate::support::committees::{CommitteeSort, CommitteeView};

const COMMITTEE_VIEWS: &[&str] = &[
    "all",
    "active",
    "archived",
    "trash",
    "overdue",
    "today",
    "open",
    "completed",
];
const MEMBER_ROLES: &[&str] = &["chair", "vice_chair", "secretary", "member", "observer"];
const DECISION_STATUSES: &[&str] = &["pending_implementation", "implemented", "deferred", "superseded"];

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "committees_list",
            title: "List committees",
            description: "List visible committees and view counts with optional search, scope, and sort.",
            domain: McpDomain::Committees,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: list_in,
            output_schema: || list_schema(committee_row_s(), COMMITTEE_VIEWS),
            handler: |ctx, args| Box::pin(handle_list(ctx, args)),
        },
        ToolSpec {
            name: "committees_get",
            title: "Get committee detail",
            description: "Get one visible committee with rights and paginated members, decisions, tasks, and notes.",
            domain: McpDomain::Committees,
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
            name: "committees_choices",
            title: "List active committee choices",
            description: "List visible active committees for task and note pickers.",
            domain: McpDomain::Committees,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: page_only_input_schema,
            output_schema: choices_out,
            handler: |ctx, args| Box::pin(handle_choices(ctx, args)),
        },
        ToolSpec {
            name: "committees_create",
            title: "Create committee",
            description: "Create a committee (enforces unique live committee name).",
            domain: McpDomain::Committees,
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
            name: "committees_update",
            title: "Update committee",
            description: "Patch one or more fields of a live committee at the expected revision.",
            domain: McpDomain::Committees,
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
            name: "committees_reorder",
            title: "Reorder committees",
            description: "Reorder live committees (requires browser approval).",
            domain: McpDomain::Committees,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: reorder_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_reorder(ctx, args)),
        },
        ToolSpec {
            name: "committees_delete",
            title: "Move committee to trash",
            description: "Soft-delete a committee and its roster and decisions (requires browser approval).",
            domain: McpDomain::Committees,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: version_in,
            output_schema: removed_schema,
            handler: |ctx, args| Box::pin(handle_delete(ctx, args)),
        },
        ToolSpec {
            name: "committees_restore",
            title: "Restore committee from trash",
            description: "Restore a soft-deleted committee using its revision and original deletion op UUID.",
            domain: McpDomain::Committees,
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
            name: "committee_members_add",
            title: "Add committee member",
            description: "Add a free-text member seat to a live committee roster.",
            domain: McpDomain::Committees,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: member_add_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_member_add(ctx, args)),
        },
        ToolSpec {
            name: "committee_members_update",
            title: "Update committee member",
            description: "Update a live member seat under the specified committee.",
            domain: McpDomain::Committees,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: member_update_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_member_update(ctx, args)),
        },
        ToolSpec {
            name: "committee_members_remove",
            title: "Remove committee member",
            description: "Remove a member seat from a committee roster (requires browser approval).",
            domain: McpDomain::Committees,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: child_remove_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_member_remove(ctx, args)),
        },
        ToolSpec {
            name: "committee_decisions_add",
            title: "Add committee decision",
            description: "Record a formal decision/resolution under a live committee.",
            domain: McpDomain::Committees,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: decision_add_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_decision_add(ctx, args)),
        },
        ToolSpec {
            name: "committee_decisions_update",
            title: "Update committee decision",
            description: "Patch one or more fields of a live decision under the specified committee.",
            domain: McpDomain::Committees,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: decision_update_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_decision_update(ctx, args)),
        },
        ToolSpec {
            name: "committee_decisions_remove",
            title: "Remove committee decision",
            description: "Remove a decision from a committee (requires browser approval).",
            domain: McpDomain::Committees,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: child_remove_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_decision_remove(ctx, args)),
        },
        ToolSpec {
            name: "committees_create_task",
            title: "Create task in committee",
            description: "Create a task assigned to a visible active committee.",
            domain: McpDomain::Committees,
            extra_domains: &[McpDomain::Tasks],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: committee_task_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_create_task(ctx, args)),
        },
        ToolSpec {
            name: "committee_decisions_create_task",
            title: "Create task for committee decision",
            description: "Create an implementation task linked to a committee decision.",
            domain: McpDomain::Committees,
            extra_domains: &[McpDomain::Tasks],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: decision_task_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_decision_create_task(ctx, args)),
        },
    ]
}

fn project_committee_row(ctx: &McpRequestContext, row: &committees::CommitteeRow) -> Value {
    let stats = if ctx.allows_domain(McpDomain::Tasks) {
        json!({
            "open": row.stats.open,
            "completed": row.stats.completed,
            "overdue": row.stats.overdue,
            "today": row.stats.today,
        })
    } else {
        json!({ "open": 0, "completed": 0, "overdue": 0, "today": 0 })
    };

    json!({
        "id": row.id,
        "revision": row.revision,
        "name": row.name,
        "scope": row.scope,
        "status": row.status,
        "ownership": row.ownership,
        "stats": stats,
        "last_note_date": if ctx.allows_domain(McpDomain::Notes) {
            row.last_note_date.map(|d| d.to_string())
        } else {
            None
        },
        "chair": row.chair,
        "member_count": row.member_count,
    })
}

async fn load_visible_committee(ctx: &McpRequestContext, id: Uuid) -> ToolResult<Committee> {
    let Some(committee) = Committee::find(id)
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
    Ok(committee)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    cursor: Option<String>,
    limit: Option<i64>,
    #[serde(default)]
    view: CommitteeView,
    q: Option<String>,
    scope: Option<CommitteeScope>,
    sort: Option<CommitteeSort>,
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
struct PageArgs {
    cursor: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    request_id: String,
    name: String,
    description: Option<String>,
    ownership: Option<String>,
    #[serde(default)]
    scope: CommitteeScope,
    #[serde(default)]
    status: CommitteeStatus,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommitteePatch {
    #[serde(default)]
    name: Sometimes<String>,
    #[serde(default)]
    description: Sometimes<Option<String>>,
    #[serde(default)]
    ownership: Sometimes<Option<String>>,
    #[serde(default)]
    scope: Sometimes<CommitteeScope>,
    #[serde(default)]
    status: Sometimes<CommitteeStatus>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    changes: CommitteePatch,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReorderArgs {
    request_id: String,
    ids: Vec<Uuid>,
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
struct RestoreArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    op: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberAddArgs {
    request_id: String,
    committee_id: Uuid,
    name: String,
    #[serde(default)]
    role: CommitteeMemberRole,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberPatch {
    #[serde(default)]
    name: Sometimes<String>,
    #[serde(default)]
    role: Sometimes<CommitteeMemberRole>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberUpdateArgs {
    request_id: String,
    committee_id: Uuid,
    id: Uuid,
    revision: i64,
    changes: MemberPatch,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChildRemoveArgs {
    request_id: String,
    committee_id: Uuid,
    id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecisionAddArgs {
    request_id: String,
    committee_id: Uuid,
    title: String,
    reference_code: Option<String>,
    rationale: Option<String>,
    decision_date: Option<Date>,
    #[serde(default)]
    status: DecisionStatus,
    source_note_id: Option<Uuid>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecisionPatch {
    #[serde(default)]
    title: Sometimes<String>,
    #[serde(default)]
    reference_code: Sometimes<String>,
    #[serde(default)]
    rationale: Sometimes<Option<String>>,
    #[serde(default)]
    decision_date: Sometimes<Date>,
    #[serde(default)]
    status: Sometimes<DecisionStatus>,
    #[serde(default)]
    source_note_id: Sometimes<Option<Uuid>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecisionUpdateArgs {
    request_id: String,
    committee_id: Uuid,
    id: Uuid,
    revision: i64,
    changes: DecisionPatch,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CommitteeTaskArgs {
    request_id: String,
    committee_id: Uuid,
    title: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DecisionTaskArgs {
    request_id: String,
    committee_id: Uuid,
    decision_id: Uuid,
    title: String,
}

async fn handle_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: ListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let query = committees::CommitteeQuery {
        view: input.view,
        search: input.q.clone(),
        scope: input.scope,
        sort: input.sort,
        viewer,
    };

    let counts = committees::counts(&query)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let rows = committees::list_page(&query, 500)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_items();
    let items: Vec<Value> = rows.iter().map(|r| project_committee_row(&ctx, r)).collect();

    let filters = json!({
        "view": input.view,
        "q": input.q,
        "scope": input.scope,
        "sort": input.sort,
    });
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "committees_list",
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
    let committee = load_visible_committee(&ctx, id).await?;

    let input: GetArgs = decode_strict(args, &ctx.trace_id)?;
    check_detail_cursor(input.cursor.as_deref(), input.section.as_deref(), &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    if let Some(sec) = input.section.as_deref()
        && !matches!(sec, "members" | "decisions" | "tasks" | "notes")
    {
        return Err(ToolError::validation(&ctx.trace_id, "section", "invalid_section"));
    }

    let detail = committees::detail(committee, &ctx.user)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let mut obj = project_committee_row(&ctx, &detail.row)
        .as_object()
        .cloned()
        .unwrap_or_default();
    obj.insert("description".to_owned(), json!(detail.description));
    obj.insert("next_decision_code".to_owned(), json!(detail.next_decision_code));
    obj.insert("deleted_at".to_owned(), json!(detail.row.deleted_at));
    obj.insert("deleted_op_id".to_owned(), json!(detail.deleted_op_id));
    obj.insert("can_edit".to_owned(), json!(detail.can_edit));
    obj.insert("can_delete".to_owned(), json!(detail.can_delete));

    let members: Vec<Value> = detail
        .members
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id,
                "revision": m.revision,
                "name": m.name,
                "role": m.role,
                "sort_order": m.sort_order,
            })
        })
        .collect();

    let decisions: Vec<Value> = detail
        .decisions
        .into_iter()
        .map(|d| {
            let source_note = if ctx.allows_domain(McpDomain::Notes) {
                d.source_note.map(|n| json!({ "id": n.id, "title": n.title }))
            } else {
                None
            };
            json!({
                "id": d.id,
                "revision": d.revision,
                "title": d.title,
                "reference_code": d.reference_code,
                "rationale": d.rationale,
                "decision_date": d.decision_date.to_string(),
                "status": d.status,
                "source_note": source_note,
                "tasks_total": if ctx.allows_domain(McpDomain::Tasks) { d.tasks_total } else { 0 },
                "tasks_completed": if ctx.allows_domain(McpDomain::Tasks) { d.tasks_completed } else { 0 },
            })
        })
        .collect();

    let tasks_items: Vec<Value> = if ctx.allows_domain(McpDomain::Tasks) {
        detail
            .tasks
            .into_iter()
            .map(|t| crate::mcp::tools::tasks::project_task_row(&ctx, t))
            .collect()
    } else {
        Vec::new()
    };

    let notes_items: Vec<Value> = if ctx.allows_domain(McpDomain::Notes) {
        detail
            .notes
            .iter()
            .map(|n| crate::mcp::tools::notes::project_note_row(&ctx, n))
            .collect()
    } else {
        Vec::new()
    };

    match input.section.as_deref() {
        None => {
            let (mp, mn) = paginate_slice(
                &ctx,
                "committees_get",
                Some(id),
                Some("members"),
                &json!({}),
                members,
                (None, limit),
            )?;
            let (dp, dn) = paginate_slice(
                &ctx,
                "committees_get",
                Some(id),
                Some("decisions"),
                &json!({}),
                decisions,
                (None, limit),
            )?;
            obj.insert("members".to_owned(), json!({ "items": mp, "next_cursor": mn }));
            obj.insert("decisions".to_owned(), json!({ "items": dp, "next_cursor": dn }));
            if ctx.allows_domain(McpDomain::Tasks) {
                let (tp, tn) = paginate_slice(
                    &ctx,
                    "committees_get",
                    Some(id),
                    Some("tasks"),
                    &json!({}),
                    tasks_items,
                    (None, limit),
                )?;
                obj.insert("tasks".to_owned(), json!({ "items": tp, "next_cursor": tn }));
            }
            if ctx.allows_domain(McpDomain::Notes) {
                let (np, nn) = paginate_slice(
                    &ctx,
                    "committees_get",
                    Some(id),
                    Some("notes"),
                    &json!({}),
                    notes_items,
                    (None, limit),
                )?;
                obj.insert("notes".to_owned(), json!({ "items": np, "next_cursor": nn }));
            }
        }
        Some("members") => {
            let (p, n) = paginate_slice(
                &ctx,
                "committees_get",
                Some(id),
                Some("members"),
                &json!({}),
                members,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("members".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        Some("decisions") => {
            let (p, n) = paginate_slice(
                &ctx,
                "committees_get",
                Some(id),
                Some("decisions"),
                &json!({}),
                decisions,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("decisions".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        Some("tasks") => {
            let (p, n) = paginate_slice(
                &ctx,
                "committees_get",
                Some(id),
                Some("tasks"),
                &json!({}),
                tasks_items,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("tasks".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        Some("notes") => {
            let (p, n) = paginate_slice(
                &ctx,
                "committees_get",
                Some(id),
                Some("notes"),
                &json!({}),
                notes_items,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("notes".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        _ => {}
    }

    Ok(Value::Object(obj))
}

async fn handle_choices(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let items: Vec<Value> = committees::choices(None, viewer)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|c| json!({ "id": c.id, "name": c.name, "status": c.status }))
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "committees_choices",
        None,
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_create(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(CommitteePolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot create committees."));
    }

    let input: CreateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let name = normalize_title(&input.name, "name", &ctx.trace_id)?;
    let description = normalize_opt_string(input.description, "description", MAX_TEXT_CHARS, &ctx.trace_id)?;
    let ownership = normalize_opt_string(input.ownership, "ownership", 500, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "name": &name,
        "description": &description,
        "ownership": &ownership,
        "scope": input.scope,
        "status": input.status,
    }));

    let new_committee = committees::NewCommittee {
        name,
        description,
        ownership,
        scope: input.scope,
        status: input.status,
    };

    run_db_write(&ctx, "committees_create", request_id, &digest, None, || async {
        match committees::create(&ctx.user, new_committee)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            Some(c) => Ok(saved_json(request_id, c.id, c.revision)),
            None => Err(ToolError::duplicate(
                &ctx.trace_id,
                "A live committee with this name already exists.",
            )),
        }
    })
    .await
}

async fn handle_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, id).await?;
    if !ctx
        .user
        .can(CommitteePolicy::update, &committee)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot edit this committee."));
    }

    ensure_nonempty_patch(&args, &ctx.trace_id)?;
    let input: UpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let name = normalize_patch_title(input.changes.name, "name", &ctx.trace_id)?;
    let description =
        normalize_patch_opt_string(input.changes.description, "description", MAX_TEXT_CHARS, &ctx.trace_id)?;
    let ownership = normalize_patch_opt_string(input.changes.ownership, "ownership", 500, &ctx.trace_id)?;

    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "name": name.present(),
        "description": description.present(),
        "ownership": ownership.present(),
        "scope": input.changes.scope.present(),
        "status": input.changes.status.present(),
    }));

    let edit = committees::EditCommittee {
        revision: input.revision,
        name,
        description,
        ownership,
        scope: input.changes.scope,
        status: input.changes.status,
    };

    run_db_write(&ctx, "committees_update", request_id, &digest, None, || async {
        match committees::update(&ctx.user, &committee, edit)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            committees::Write::Done => {
                let rev = Committee::find(committee.id)
                    .await
                    .ok()
                    .flatten()
                    .map(|c| c.revision)
                    .unwrap_or(input.revision);
                Ok(saved_json(request_id, committee.id, rev))
            }
            committees::Write::Stale => Err(ToolError::conflict(&ctx.trace_id, "Committee revision is stale.")),
            committees::Write::NameTaken => Err(ToolError::duplicate(
                &ctx.trace_id,
                "Another live committee already uses this name.",
            )),
        }
    })
    .await
}

async fn handle_reorder(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(CommitteePolicy::update_any, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot reorder committees."));
    }

    let input: ReorderArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    validate_ids(&input.ids, 1, 200, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "ids": &input.ids }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "committees_reorder".to_owned(),
            title: "Reorder committees".to_owned(),
            summary: format!("Reorder {} committee(s)", input.ids.len()),
            effects: vec!["Updates the manual display order of the selected committees.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "committees_reorder",
        request_id,
        &digest,
        Some(approval),
        || async {
            let ok = committees::reorder(&ctx.user, &input.ids)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            if !ok {
                return Err(ToolError::conflict(
                    &ctx.trace_id,
                    "One or more committees are no longer live.",
                ));
            }
            Ok(ack_json(request_id))
        },
    )
    .await
}

async fn handle_delete(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, id).await?;
    if !ctx
        .user
        .can(CommitteePolicy::delete, &committee)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot delete this committee."));
    }

    let input: VersionArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "committee".to_owned(),
            id: committee.id,
            revision: committee.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "committees_delete".to_owned(),
            title: "Move committee to trash".to_owned(),
            summary: format!("Move committee \"{}\" to trash", committee.name),
            effects: vec!["Moves the committee, its roster, and its decisions to trash.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "committees_delete",
        request_id,
        &digest,
        Some(approval),
        || async {
            let op = str::uuid7();
            let ok = committees::delete(&ctx.user, &committee, input.revision, op)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            if !ok {
                return Err(ToolError::conflict(&ctx.trace_id, "Committee revision is stale."));
            }
            Ok(removed_json(request_id, committee.id, input.revision + 1, op))
        },
    )
    .await
}

async fn handle_restore(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, id).await?;
    if !ctx
        .user
        .can(CommitteePolicy::restore, &committee)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot restore this committee.",
        ));
    }

    let input: RestoreArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision, "op": input.op }));

    run_db_write(&ctx, "committees_restore", request_id, &digest, None, || async {
        match committees::restore(&ctx.user, &committee, input.revision, input.op)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            committees::Write::Done => Ok(saved_json(request_id, committee.id, input.revision + 1)),
            committees::Write::Stale => Err(ToolError::conflict(&ctx.trace_id, "Committee revision or op is stale.")),
            committees::Write::NameTaken => Err(ToolError::duplicate(
                &ctx.trace_id,
                "Another live committee already uses this name.",
            )),
        }
    })
    .await
}

async fn handle_member_add(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let committee_id = extract_routing_uuid(&args, "committee_id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, committee_id).await?;
    if !ctx
        .user
        .can(CommitteePolicy::update, &committee)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot manage this committee's roster.",
        ));
    }

    let input: MemberAddArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let name = normalize_title(&input.name, "name", &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "committee_id": input.committee_id,
        "name": &name,
        "role": input.role,
    }));

    let new_member = committees::NewCommitteeMember { name, role: input.role };

    run_db_write(&ctx, "committee_members_add", request_id, &digest, None, || async {
        match committees::add_member(&ctx.user, &committee, new_member)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            committees::MemberWrite::Done { id, revision } => Ok(saved_json(request_id, id, revision)),
            committees::MemberWrite::Duplicate => Err(ToolError::duplicate(
                &ctx.trace_id,
                "This member name already exists on the committee roster.",
            )),
            committees::MemberWrite::Stale => Err(ToolError::conflict(&ctx.trace_id, "Roster changed concurrently.")),
            committees::MemberWrite::CommitteeDeleted => {
                Err(ToolError::rule_violation(&ctx.trace_id, "Committee is in the trash."))
            }
        }
    })
    .await
}

async fn handle_member_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let committee_id = extract_routing_uuid(&args, "committee_id", &ctx.trace_id)?;
    let member_id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, committee_id).await?;
    let Some(member) = CommitteeMember::first_where(
        CommitteeMember::id.eq(member_id) & CommitteeMember::committee_id.eq(committee.id) & CommitteeMember::live(),
    )
    .await
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(CommitteePolicy::update, &committee)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot edit this committee's roster.",
        ));
    }

    ensure_nonempty_patch(&args, &ctx.trace_id)?;
    let input: MemberUpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let name = normalize_patch_title(input.changes.name, "name", &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "committee_id": input.committee_id,
        "id": input.id,
        "revision": input.revision,
        "name": name.present(),
        "role": input.changes.role.present(),
    }));

    let edit = committees::EditCommitteeMember {
        revision: input.revision,
        name,
        role: input.changes.role,
    };

    run_db_write(&ctx, "committee_members_update", request_id, &digest, None, || async {
        match committees::update_member(&ctx.user, &committee, &member, edit)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            committees::MemberWrite::Done { id, revision } => Ok(saved_json(request_id, id, revision)),
            committees::MemberWrite::Duplicate => Err(ToolError::duplicate(
                &ctx.trace_id,
                "This member name already exists on the committee roster.",
            )),
            committees::MemberWrite::Stale => Err(ToolError::conflict(&ctx.trace_id, "Member revision is stale.")),
            committees::MemberWrite::CommitteeDeleted => {
                Err(ToolError::rule_violation(&ctx.trace_id, "Committee is in the trash."))
            }
        }
    })
    .await
}

async fn handle_member_remove(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let committee_id = extract_routing_uuid(&args, "committee_id", &ctx.trace_id)?;
    let member_id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, committee_id).await?;
    let Some(member) = CommitteeMember::first_where(
        CommitteeMember::id.eq(member_id) & CommitteeMember::committee_id.eq(committee.id) & CommitteeMember::live(),
    )
    .await
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(CommitteePolicy::update, &committee)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot remove committee members.",
        ));
    }

    let input: ChildRemoveArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "committee_id": input.committee_id, "id": input.id }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "committee_member".to_owned(),
            id: member.id,
            revision: member.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "committee_members_remove".to_owned(),
            title: "Remove committee member".to_owned(),
            summary: format!("Remove \"{}\" from \"{}\"", member.name, committee.name),
            effects: vec!["Removes the member seat from the committee roster.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "committee_members_remove",
        request_id,
        &digest,
        Some(approval),
        || async {
            let ok = committees::remove_member(&ctx.user, &committee, &member)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            if !ok {
                return Err(ToolError::not_found(&ctx.trace_id));
            }
            Ok(ack_json(request_id))
        },
    )
    .await
}

async fn handle_decision_add(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let committee_id = extract_routing_uuid(&args, "committee_id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, committee_id).await?;
    if !ctx
        .user
        .can(CommitteePolicy::update, &committee)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot add decisions to this committee.",
        ));
    }

    let input: DecisionAddArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let title = normalize_title(&input.title, "title", &ctx.trace_id)?;
    let reference_code = normalize_opt_string(input.reference_code, "reference_code", 64, &ctx.trace_id)?;
    let rationale = normalize_opt_string(input.rationale, "rationale", MAX_TEXT_CHARS, &ctx.trace_id)?;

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
    }

    let digest = canonical_json_digest(&json!({
        "committee_id": input.committee_id,
        "title": &title,
        "reference_code": &reference_code,
        "rationale": &rationale,
        "decision_date": input.decision_date.map(|d| d.to_string()),
        "status": input.status,
        "source_note_id": input.source_note_id,
    }));

    let new_decision = committees::NewCommitteeDecision {
        reference_code,
        title,
        rationale,
        decision_date: input.decision_date,
        status: input.status,
        source_note_id: input.source_note_id,
    };

    run_db_write(&ctx, "committee_decisions_add", request_id, &digest, None, || async {
        match committees::add_decision(&ctx.user, &committee, new_decision)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            committees::DecisionWrite::Done { id, revision } => Ok(saved_json(request_id, id, revision)),
            committees::DecisionWrite::DuplicateCode => Err(ToolError::duplicate(
                &ctx.trace_id,
                "This decision reference code is already used in this committee.",
            )),
            committees::DecisionWrite::InvalidSourceNote => {
                Err(ToolError::validation(&ctx.trace_id, "source_note_id", "invalid"))
            }
            committees::DecisionWrite::CommitteeDeleted => {
                Err(ToolError::rule_violation(&ctx.trace_id, "Committee is in the trash."))
            }
            committees::DecisionWrite::Stale => {
                Err(ToolError::conflict(&ctx.trace_id, "Committee changed concurrently."))
            }
        }
    })
    .await
}

async fn handle_decision_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let committee_id = extract_routing_uuid(&args, "committee_id", &ctx.trace_id)?;
    let decision_id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, committee_id).await?;
    let Some(decision) = CommitteeDecision::first_where(
        CommitteeDecision::id.eq(decision_id)
            & CommitteeDecision::committee_id.eq(committee.id)
            & CommitteeDecision::live(),
    )
    .await
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(CommitteePolicy::update, &committee)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot edit decisions in this committee.",
        ));
    }

    ensure_nonempty_patch(&args, &ctx.trace_id)?;
    let input: DecisionUpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let title = normalize_patch_title(input.changes.title, "title", &ctx.trace_id)?;
    let reference_code = match input.changes.reference_code {
        Sometimes::Present(c) => {
            let trimmed = c.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 64 {
                return Err(ToolError::validation(&ctx.trace_id, "reference_code", "invalid_length"));
            }
            Sometimes::Present(trimmed.to_owned())
        }
        _ => Sometimes::default(),
    };
    let rationale = normalize_patch_opt_string(input.changes.rationale, "rationale", MAX_TEXT_CHARS, &ctx.trace_id)?;

    if let Some(Some(note_id)) = input.changes.source_note_id.present() {
        if !ctx.allows_domain(McpDomain::Notes) {
            return Err(ToolError::forbidden(&ctx.trace_id, "Notes domain is excluded."));
        }
        let Some(note) = Note::first_where(Note::id.eq(*note_id) & Note::live())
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
    }

    let digest = canonical_json_digest(&json!({
        "committee_id": input.committee_id,
        "id": input.id,
        "revision": input.revision,
        "title": title.present(),
        "reference_code": reference_code.present(),
        "rationale": rationale.present(),
        "decision_date": input.changes.decision_date.present().map(|d| d.to_string()),
        "status": input.changes.status.present(),
        "source_note_id": input.changes.source_note_id.present(),
    }));

    let edit = committees::EditCommitteeDecision {
        revision: input.revision,
        reference_code,
        title,
        rationale,
        decision_date: input.changes.decision_date,
        status: input.changes.status,
        source_note_id: input.changes.source_note_id,
    };

    run_db_write(
        &ctx,
        "committee_decisions_update",
        request_id,
        &digest,
        None,
        || async {
            match committees::update_decision(&ctx.user, &committee, &decision, edit)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                committees::DecisionWrite::Done { id, revision } => Ok(saved_json(request_id, id, revision)),
                committees::DecisionWrite::DuplicateCode => Err(ToolError::duplicate(
                    &ctx.trace_id,
                    "This decision reference code is already used in this committee.",
                )),
                committees::DecisionWrite::InvalidSourceNote => {
                    Err(ToolError::validation(&ctx.trace_id, "source_note_id", "invalid"))
                }
                committees::DecisionWrite::Stale => {
                    Err(ToolError::conflict(&ctx.trace_id, "Decision revision is stale."))
                }
                committees::DecisionWrite::CommitteeDeleted => {
                    Err(ToolError::rule_violation(&ctx.trace_id, "Committee is in the trash."))
                }
            }
        },
    )
    .await
}

async fn handle_decision_remove(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let committee_id = extract_routing_uuid(&args, "committee_id", &ctx.trace_id)?;
    let decision_id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, committee_id).await?;
    let Some(decision) = CommitteeDecision::first_where(
        CommitteeDecision::id.eq(decision_id)
            & CommitteeDecision::committee_id.eq(committee.id)
            & CommitteeDecision::live(),
    )
    .await
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(CommitteePolicy::update, &committee)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot remove committee decisions.",
        ));
    }

    let input: ChildRemoveArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "committee_id": input.committee_id, "id": input.id }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "committee_decision".to_owned(),
            id: decision.id,
            revision: decision.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "committee_decisions_remove".to_owned(),
            title: "Remove committee decision".to_owned(),
            summary: format!(
                "Remove decision {} ({}) from \"{}\"",
                decision.reference_code, decision.title, committee.name
            ),
            effects: vec!["Removes the decision record from the committee.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "committee_decisions_remove",
        request_id,
        &digest,
        Some(approval),
        || async {
            let ok = committees::remove_decision(&ctx.user, &committee, &decision)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            if !ok {
                return Err(ToolError::not_found(&ctx.trace_id));
            }
            Ok(ack_json(request_id))
        },
    )
    .await
}

async fn handle_create_task(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let committee_id = extract_routing_uuid(&args, "committee_id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, committee_id).await?;
    if !ctx
        .user
        .can(TaskPolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Task creation is forbidden."));
    }
    if committee.deleted_at.is_some() || committee.status != CommitteeStatus::Active {
        return Err(ToolError::validation(&ctx.trace_id, "committee_id", "archived"));
    }

    let input: CommitteeTaskArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let title = normalize_title(&input.title, "title", &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "committee_id": input.committee_id, "title": &title }));

    let new_task = tasks::NewTask {
        title,
        description: None,
        status: TaskStatus::default(),
        priority: None,
        due_date: None,
        parent_id: None,
        owner_id: None,
        committee_id: Some(committee.id),
        source_note_id: None,
    };

    run_db_write(&ctx, "committees_create_task", request_id, &digest, None, || async {
        match tasks::create(&ctx.user, new_task.clone())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            Some(task) => Ok(saved_json(request_id, task.id, task.revision)),
            None => Err(ToolError::rule_violation(&ctx.trace_id, "Could not create task.")),
        }
    })
    .await
}

async fn handle_decision_create_task(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let committee_id = extract_routing_uuid(&args, "committee_id", &ctx.trace_id)?;
    let decision_id = extract_routing_uuid(&args, "decision_id", &ctx.trace_id)?;
    let committee = load_visible_committee(&ctx, committee_id).await?;
    let Some(decision) = CommitteeDecision::first_where(
        CommitteeDecision::id.eq(decision_id)
            & CommitteeDecision::committee_id.eq(committee.id)
            & CommitteeDecision::live(),
    )
    .await
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(TaskPolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "Task creation is forbidden."));
    }
    if committee.deleted_at.is_some() || committee.status != CommitteeStatus::Active {
        return Err(ToolError::validation(&ctx.trace_id, "committee_id", "archived"));
    }

    let input: DecisionTaskArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let title = normalize_title(&input.title, "title", &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "committee_id": input.committee_id,
        "decision_id": input.decision_id,
        "title": &title,
    }));

    run_db_write(
        &ctx,
        "committee_decisions_create_task",
        request_id,
        &digest,
        None,
        || async {
            match committees::add_decision_task(&ctx.user, &committee, &decision, title.clone())
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            {
                Some(task) => Ok(saved_json(request_id, task.id, task.revision)),
                None => Err(ToolError::rule_violation(
                    &ctx.trace_id,
                    "Could not create decision task.",
                )),
            }
        },
    )
    .await
}

fn kind_s() -> Value {
    enum_s(&["internal", "external"])
}

fn status_s() -> Value {
    enum_s(&["active", "archived"])
}

fn committee_row_s() -> Value {
    let stats = nested_object(
        vec![
            ("open", int_s(Some(0), None)),
            ("completed", int_s(Some(0), None)),
            ("overdue", int_s(Some(0), None)),
            ("today", int_s(Some(0), None)),
        ],
        &["open", "completed", "overdue", "today"],
    );
    nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", str_s(None, None)),
            ("scope", kind_s()),
            ("status", status_s()),
            ("ownership", nullable(str_s(None, None))),
            ("stats", stats),
            ("last_note_date", nullable(date_s())),
            ("chair", nullable(str_s(None, None))),
            ("member_count", int_s(Some(0), None)),
        ],
        &[
            "id",
            "revision",
            "name",
            "scope",
            "status",
            "ownership",
            "stats",
            "last_note_date",
            "chair",
            "member_count",
        ],
    )
}

fn list_in() -> JsonObject {
    let mut props = page_props();
    props.push(("view", enum_s(COMMITTEE_VIEWS)));
    props.push(("q", str_s(None, Some(200))));
    props.push(("scope", kind_s()));
    props.push(("sort", enum_s(&["name", "status", "open_tasks", "manual"])));
    object_schema(props, &[])
}

fn get_in() -> JsonObject {
    let mut props = page_props();
    props.push(("id", uuid_s()));
    props.push(("section", enum_s(&["members", "decisions", "tasks", "notes"])));
    object_schema(props, &["id"])
}

fn get_out() -> JsonObject {
    let member = nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", str_s(None, None)),
            ("role", enum_s(MEMBER_ROLES)),
            ("sort_order", int_s(None, None)),
        ],
        &["id", "revision", "name", "role", "sort_order"],
    );
    let decision = nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("title", str_s(None, None)),
            ("reference_code", str_s(None, None)),
            ("rationale", nullable(text_s())),
            ("decision_date", date_s()),
            ("status", enum_s(DECISION_STATUSES)),
            ("source_note", nullable(link_s())),
            ("tasks_total", int_s(Some(0), None)),
            ("tasks_completed", int_s(Some(0), None)),
        ],
        &[
            "id",
            "revision",
            "title",
            "reference_code",
            "rationale",
            "decision_date",
            "status",
            "source_note",
            "tasks_total",
            "tasks_completed",
        ],
    );
    let stats = nested_object(
        vec![
            ("open", int_s(Some(0), None)),
            ("completed", int_s(Some(0), None)),
            ("overdue", int_s(Some(0), None)),
            ("today", int_s(Some(0), None)),
        ],
        &["open", "completed", "overdue", "today"],
    );
    object_schema(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", str_s(None, None)),
            ("scope", kind_s()),
            ("status", status_s()),
            ("ownership", nullable(str_s(None, None))),
            ("stats", stats),
            ("last_note_date", nullable(date_s())),
            ("chair", nullable(str_s(None, None))),
            ("member_count", int_s(Some(0), None)),
            ("description", nullable(text_s())),
            ("next_decision_code", str_s(None, None)),
            ("deleted_at", nullable(time_s())),
            ("deleted_op_id", nullable(uuid_s())),
            ("can_edit", bool_s()),
            ("can_delete", bool_s()),
            ("members", page_of_val(member)),
            ("decisions", page_of_val(decision)),
            ("tasks", page_of_val(crate::mcp::tools::tasks::task_or_limited_schema())),
            ("notes", page_of_val(crate::mcp::tools::notes::note_row_schema())),
        ],
        &[
            "id",
            "revision",
            "name",
            "scope",
            "status",
            "next_decision_code",
            "can_edit",
            "can_delete",
        ],
    )
}

fn choices_out() -> JsonObject {
    page_of_schema(nested_object(
        vec![("id", uuid_s()), ("name", str_s(None, None)), ("status", status_s())],
        &["id", "name", "status"],
    ))
}

fn create_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("name", title_s()),
            ("description", nullable(text_s())),
            ("ownership", nullable(str_s(None, Some(500)))),
            ("scope", kind_s()),
            ("status", status_s()),
        ],
        &["request_id", "name"],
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
                    ("name", title_s()),
                    ("description", nullable(text_s())),
                    ("ownership", nullable(str_s(None, Some(500)))),
                    ("scope", kind_s()),
                    ("status", status_s()),
                ]),
            ),
        ],
        &["request_id", "id", "revision", "changes"],
    )
}

fn reorder_in() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("ids", ids_s(1, 200))],
        &["request_id", "ids"],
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

fn member_add_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("committee_id", uuid_s()),
            ("name", title_s()),
            ("role", enum_s(MEMBER_ROLES)),
        ],
        &["request_id", "committee_id", "name"],
    )
}

fn member_update_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("committee_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            (
                "changes",
                patch_object(vec![("name", title_s()), ("role", enum_s(MEMBER_ROLES))]),
            ),
        ],
        &["request_id", "committee_id", "id", "revision", "changes"],
    )
}

fn child_remove_in() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("committee_id", uuid_s()), ("id", uuid_s())],
        &["request_id", "committee_id", "id"],
    )
}

fn decision_add_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("committee_id", uuid_s()),
            ("title", title_s()),
            ("reference_code", nullable(str_s(Some(1), Some(64)))),
            ("rationale", nullable(text_s())),
            ("decision_date", date_s()),
            ("status", enum_s(DECISION_STATUSES)),
            ("source_note_id", nullable(uuid_s())),
        ],
        &["request_id", "committee_id", "title"],
    )
}

fn decision_update_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("committee_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            (
                "changes",
                patch_object(vec![
                    ("title", title_s()),
                    ("reference_code", str_s(Some(1), Some(64))),
                    ("rationale", nullable(text_s())),
                    ("decision_date", date_s()),
                    ("status", enum_s(DECISION_STATUSES)),
                    ("source_note_id", nullable(uuid_s())),
                ]),
            ),
        ],
        &["request_id", "committee_id", "id", "revision", "changes"],
    )
}

fn committee_task_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("committee_id", uuid_s()),
            ("title", title_s()),
        ],
        &["request_id", "committee_id", "title"],
    )
}

fn decision_task_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("committee_id", uuid_s()),
            ("decision_id", uuid_s()),
            ("title", title_s()),
        ],
        &["request_id", "committee_id", "decision_id", "title"],
    )
}
