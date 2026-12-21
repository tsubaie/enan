use laravel::auth::Authorizable;
use laravel::str::Uuid;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actions::objectives;
use crate::config::mcp::McpDomain;
use crate::mcp::McpRequestContext;
use crate::mcp::approvals::{AffectedVersion, ApprovalReviewPayload, ApprovalSpec};
use crate::mcp::cursors::{paginate_slice, parse_limit};
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::receipts::{canonical_json_digest, run_db_write};
use crate::mcp::registry::{ToolScopeTier, ToolSpec};
use crate::mcp::schema::{
    ack_schema, choice_s, ids_s, int_s, nested_object, object_schema, page_of_schema, page_only_input_schema,
    saved_schema, str_s, title_s, uuid_s,
};
use crate::mcp::tools::common::{
    ack_json, decode_strict, extract_routing_uuid, normalize_title, parse_request_id, saved_json, validate_ids,
};
use crate::models::{Objective, ObjectivePolicy};

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "objectives_options",
            title: "List objective options",
            description: "List live strategic objective options for KPI assignment.",
            domain: McpDomain::Objectives,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: page_only_input_schema,
            output_schema: || page_of_schema(choice_s()),
            handler: |ctx, args| Box::pin(handle_options(ctx, args)),
        },
        ToolSpec {
            name: "objectives_list",
            title: "List objectives (admin)",
            description: "List live objectives with revisions and KPI counts (administrator only).",
            domain: McpDomain::Objectives,
            extra_domains: &[],
            tier: ToolScopeTier::A,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: page_only_input_schema,
            output_schema: list_out,
            handler: |ctx, args| Box::pin(handle_list(ctx, args)),
        },
        ToolSpec {
            name: "objectives_create",
            title: "Create objective",
            description: "Create a strategic objective (administrator only; requires browser approval).",
            domain: McpDomain::Objectives,
            extra_domains: &[],
            tier: ToolScopeTier::M,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: create_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_create(ctx, args)),
        },
        ToolSpec {
            name: "objectives_update",
            title: "Update objective",
            description: "Rename a strategic objective (administrator only; requires browser approval).",
            domain: McpDomain::Objectives,
            extra_domains: &[],
            tier: ToolScopeTier::M,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: update_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_update(ctx, args)),
        },
        ToolSpec {
            name: "objectives_delete",
            title: "Delete objective",
            description: "Delete a strategic objective; KPIs keep naming it as archived (no restore route; requires browser approval).",
            domain: McpDomain::Objectives,
            extra_domains: &[],
            tier: ToolScopeTier::MPlusD,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: delete_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_delete(ctx, args)),
        },
        ToolSpec {
            name: "objectives_reorder",
            title: "Reorder objectives",
            description: "Reorder live strategic objectives (administrator only; requires browser approval).",
            domain: McpDomain::Objectives,
            extra_domains: &[],
            tier: ToolScopeTier::M,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: true,
            input_schema: reorder_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_reorder(ctx, args)),
        },
    ]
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
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReorderArgs {
    request_id: String,
    ids: Vec<Uuid>,
}

async fn handle_options(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let items: Vec<Value> = objectives::options()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|o| json!({ "id": o.id, "name": o.name }))
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "objectives_options",
        None,
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(ObjectivePolicy::manage, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Objective management requires an administrator.",
        ));
    }
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let items: Vec<Value> = objectives::list()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|o| {
            json!({
                "id": o.id,
                "revision": o.revision,
                "name": o.name,
                "kpi_count": o.kpi_count,
            })
        })
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "objectives_list",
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
        .can(ObjectivePolicy::manage, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Objective management requires an administrator.",
        ));
    }
    let input: CreateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let name = normalize_title(&input.name, "name", &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "name": &name }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "objectives_create".to_owned(),
            title: "Create strategic objective".to_owned(),
            summary: format!("Create objective \"{name}\""),
            effects: vec!["Adds a new strategic objective to workspace administration.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "objectives_create",
        request_id,
        &digest,
        Some(approval),
        || async {
            let created = objectives::create(&ctx.user, name.clone())
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            Ok(saved_json(request_id, created.id, created.revision))
        },
    )
    .await
}

async fn handle_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(ObjectivePolicy::manage, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Objective management requires an administrator.",
        ));
    }
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(objective) = Objective::first_where(Objective::id.eq(id) & Objective::live())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };

    let input: UpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let name = normalize_title(&input.name, "name", &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "name": &name,
    }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "objective".to_owned(),
            id: objective.id,
            revision: objective.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "objectives_update".to_owned(),
            title: "Rename strategic objective".to_owned(),
            summary: format!("Rename objective \"{}\" to \"{name}\"", objective.name),
            effects: vec!["Updates the strategic objective name across linked KPIs.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "objectives_update",
        request_id,
        &digest,
        Some(approval),
        || async {
            let ok = objectives::update(&ctx.user, &objective, input.revision, Some(&name))
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            if !ok {
                return Err(ToolError::conflict(&ctx.trace_id, "Objective revision is stale."));
            }
            Ok(saved_json(request_id, objective.id, input.revision + 1))
        },
    )
    .await
}

async fn handle_delete(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(ObjectivePolicy::manage, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Objective management requires an administrator.",
        ));
    }
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(objective) = Objective::first_where(Objective::id.eq(id) & Objective::live())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };

    let input: DeleteArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "objective".to_owned(),
            id: objective.id,
            revision: objective.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "objectives_delete".to_owned(),
            title: "Delete strategic objective".to_owned(),
            summary: format!("Delete objective \"{}\"", objective.name),
            effects: vec![
                "Objectives have no restore route; linked KPIs remain and display it as archived.".to_owned(),
            ],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "objectives_delete",
        request_id,
        &digest,
        Some(approval),
        || async {
            let ok = objectives::delete(&ctx.user, &objective, input.revision)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            if !ok {
                return Err(ToolError::conflict(&ctx.trace_id, "Objective revision is stale."));
            }
            Ok(ack_json(request_id))
        },
    )
    .await
}

async fn handle_reorder(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(ObjectivePolicy::manage, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Objective management requires an administrator.",
        ));
    }
    let input: ReorderArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    validate_ids(&input.ids, 1, 200, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "ids": &input.ids }));

    let rows = Objective::query()
        .filter(Objective::id.is_in(&input.ids) & Objective::live())
        .get()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let versions: Vec<AffectedVersion> = rows
        .iter()
        .map(|o| AffectedVersion {
            kind: "objective".to_owned(),
            id: o.id,
            revision: o.revision,
        })
        .collect();

    let approval = ApprovalSpec {
        affected_versions: versions,
        review: ApprovalReviewPayload {
            tool: "objectives_reorder".to_owned(),
            title: "Reorder strategic objectives".to_owned(),
            summary: format!("Reorder {} strategic objective(s)", input.ids.len()),
            effects: vec!["Changes the display order of strategic objectives on the KPI scorecard.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "objectives_reorder",
        request_id,
        &digest,
        Some(approval),
        || async {
            let ok = objectives::reorder(&ctx.user, &input.ids)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            if !ok {
                return Err(ToolError::conflict(
                    &ctx.trace_id,
                    "One or more objectives no longer exist.",
                ));
            }
            Ok(ack_json(request_id))
        },
    )
    .await
}

fn list_out() -> rmcp::model::JsonObject {
    page_of_schema(nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", str_s(None, None)),
            ("kpi_count", int_s(Some(0), None)),
        ],
        &["id", "revision", "name", "kpi_count"],
    ))
}

fn create_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("name", title_s())],
        &["request_id", "name"],
    )
}

fn update_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", title_s()),
        ],
        &["request_id", "id", "revision", "name"],
    )
}

fn delete_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
        ],
        &["request_id", "id", "revision"],
    )
}

fn reorder_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("ids", ids_s(1, 200))],
        &["request_id", "ids"],
    )
}
