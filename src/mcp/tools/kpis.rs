use std::collections::HashSet;

use laravel::auth::Authorizable;
use laravel::str::{self, Uuid};
use laravel::time::civil::Date;
use laravel::validation::Sometimes;
use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actions::kpis::{self, Named, TargetChange};
use crate::config::mcp::McpDomain;
use crate::mcp::McpRequestContext;
use crate::mcp::approvals::{AffectedVersion, ApprovalReviewPayload, ApprovalSpec};
use crate::mcp::cursors::{paginate_slice, parse_limit};
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::receipts::{canonical_json_digest, normalize_decimal_str, run_db_write};
use crate::mcp::registry::{ToolScopeTier, ToolSpec};
use crate::mcp::schema::{
    ack_schema, array_s, bool_s, choice_s, date_s, dec_s, enum_s, ids_s, int_s, list_schema, nested_object, nullable,
    num_s, object_schema, page_of_schema, page_of_val, page_only_input_schema, page_props, patch_object,
    removed_schema, saved_schema, str_s, text_s, time_s, title_s, uuid_s,
};
use crate::mcp::tools::common::{
    MAX_TEXT_CHARS, ack_json, check_detail_cursor, decode_strict, ensure_nonempty_patch, extract_routing_uuid,
    normalize_opt_string, normalize_patch_opt_string, normalize_patch_title, normalize_title, parse_bounded_decimal,
    parse_request_id, removed_json, saved_json, validate_ids,
};
use crate::models::{Direction, Frequency, Kpi, KpiPolicy, KpiReading, McpApproval, Objective, Person, Unit};
use crate::support::kpis::{Compare, KpiSort, KpiView};

const KPI_VIEWS: &[&str] = &[
    "all",
    "attention",
    "on_target",
    "near_target",
    "off_target",
    "no_data",
    "stale",
    "no_target",
    "trash",
];
const UNITS: &[&str] = &["count", "percent", "sar", "usd", "points"];
const DIRECTIONS: &[&str] = &["higher", "lower"];
const FREQUENCIES: &[&str] = &["monthly", "quarterly", "annual"];
const STATUSES: &[&str] = &[
    "on_target",
    "near_target",
    "off_target",
    "no_data",
    "stale",
    "no_target",
];

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "kpis_list",
            title: "List KPIs",
            description: "List visible KPIs and view counts with computed scorecard metadata.",
            domain: McpDomain::Kpis,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: list_in,
            output_schema: || list_schema(kpi_row_schema(), KPI_VIEWS),
            handler: |ctx, args| Box::pin(handle_list(ctx, args)),
        },
        ToolSpec {
            name: "kpis_get",
            title: "Get KPI detail",
            description: "Get one visible KPI with rights and paginated readings, targets, periods, and history.",
            domain: McpDomain::Kpis,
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
            name: "kpis_categories",
            title: "List KPI categories",
            description: "List categories in use on visible live KPIs.",
            domain: McpDomain::Kpis,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: page_only_input_schema,
            output_schema: || page_of_schema(str_s(None, None)),
            handler: |ctx, args| Box::pin(handle_categories(ctx, args)),
        },
        ToolSpec {
            name: "kpis_create",
            title: "Create KPI",
            description: "Create a KPI (defaults unit=count, direction=higher, frequency=quarterly; auto-assigns owner for own-scoped members).",
            domain: McpDomain::Kpis,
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
            name: "kpis_update",
            title: "Update KPI",
            description: "Patch one or more definition fields of a live KPI at the expected revision.",
            domain: McpDomain::Kpis,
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
            name: "kpis_reorder",
            title: "Reorder KPIs",
            description: "Reorder live KPIs (requires full workspace visibility and browser approval).",
            domain: McpDomain::Kpis,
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
            name: "kpis_delete",
            title: "Move KPI to trash",
            description: "Soft-delete a KPI and its readings and targets (requires browser approval).",
            domain: McpDomain::Kpis,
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
            name: "kpis_restore",
            title: "Restore KPI from trash",
            description: "Restore a soft-deleted KPI using its revision and original deletion op UUID.",
            domain: McpDomain::Kpis,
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
            name: "kpi_readings_list",
            title: "List KPI readings",
            description: "List paginated readings of a visible KPI.",
            domain: McpDomain::Kpis,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: kpi_child_list_in,
            output_schema: || page_of_schema(reading_s()),
            handler: |ctx, args| Box::pin(handle_readings_list(ctx, args)),
        },
        ToolSpec {
            name: "kpi_readings_add",
            title: "Add KPI reading",
            description: "Record a reading for a KPI date. Duplicate dates return duplicate unless overwrite=true (which requires browser approval bound to the observed reading revision).",
            domain: McpDomain::Kpis,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: reading_add_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_reading_add(ctx, args)),
        },
        ToolSpec {
            name: "kpi_readings_update",
            title: "Update KPI reading note",
            description: "Update or clear (null) the note of an existing live KPI reading at the expected revision.",
            domain: McpDomain::Kpis,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: reading_update_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_reading_update(ctx, args)),
        },
        ToolSpec {
            name: "kpi_readings_remove",
            title: "Remove KPI reading",
            description: "Soft-delete a reading from a KPI (requires browser approval).",
            domain: McpDomain::Kpis,
            extra_domains: &[],
            tier: ToolScopeTier::D,
            read_only: false,
            destructive: true,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: reading_remove_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_reading_remove(ctx, args)),
        },
        ToolSpec {
            name: "kpi_targets_list",
            title: "List KPI targets",
            description: "List paginated targets for a visible KPI.",
            domain: McpDomain::Kpis,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: kpi_child_list_in,
            output_schema: || page_of_schema(target_s()),
            handler: |ctx, args| Box::pin(handle_targets_list(ctx, args)),
        },
        ToolSpec {
            name: "kpi_targets_set",
            title: "Set KPI targets",
            description: "Set or clear (null) 1 to 40 distinct period targets on a KPI (creator or admin on owned KPIs; requires browser approval).",
            domain: McpDomain::Kpis,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: targets_set_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_targets_set(ctx, args)),
        },
    ]
}

pub fn project_kpi_row(ctx: &McpRequestContext, row: kpis::KpiRow) -> Value {
    let owner = if ctx.allows_domain(McpDomain::People) {
        row.owner.map(|o| json!({ "id": o.id, "name": o.name }))
    } else {
        None
    };

    json!({
        "id": row.id,
        "revision": row.revision,
        "name": row.name,
        "unit": row.unit,
        "direction": row.direction,
        "frequency": row.frequency,
        "category": row.category,
        "objective_id": row.objective_id,
        "objective_name": row.objective_name,
        "objective_deleted": row.objective_deleted,
        "owner": owner,
        "reminders_enabled": row.reminders_enabled,
        "sort_order": row.sort_order,
        "meta": {
            "current": row.meta.current,
            "current_date": row.meta.current_date.map(|d| d.to_string()),
            "value": row.meta.value,
            "percent_change": row.meta.percent_change,
            "effective_target": row.meta.effective_target,
            "status": row.meta.status,
            "achievement": row.meta.achievement,
        },
    })
}

async fn load_visible_kpi(ctx: &McpRequestContext, id: Uuid) -> ToolResult<Kpi> {
    let Some(kpi) = Kpi::find(id).await.map_err(|_| ToolError::unavailable(&ctx.trace_id))? else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(KpiPolicy::view, &kpi)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::not_found(&ctx.trace_id));
    }
    Ok(kpi)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    cursor: Option<String>,
    limit: Option<i64>,
    #[serde(default)]
    view: KpiView,
    q: Option<String>,
    sort: Option<KpiSort>,
    objective: Option<String>,
    category: Option<String>,
    owner: Option<String>,
    period: Option<Compare>,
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
struct ChildListArgs {
    #[serde(rename = "kpi_id")]
    _kpi_id: Uuid,
    cursor: Option<String>,
    limit: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    request_id: String,
    name: String,
    #[serde(default)]
    unit: Unit,
    #[serde(default)]
    direction: Direction,
    #[serde(default)]
    frequency: Frequency,
    category: Option<String>,
    objective_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    notes: Option<String>,
    #[serde(default)]
    reminders_enabled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KpiPatch {
    #[serde(default)]
    name: Sometimes<String>,
    #[serde(default)]
    unit: Sometimes<Unit>,
    #[serde(default)]
    direction: Sometimes<Direction>,
    #[serde(default)]
    frequency: Sometimes<Frequency>,
    #[serde(default)]
    category: Sometimes<Option<String>>,
    #[serde(default)]
    objective_id: Sometimes<Option<Uuid>>,
    #[serde(default)]
    owner_id: Sometimes<Option<Uuid>>,
    #[serde(default)]
    notes: Sometimes<Option<String>>,
    #[serde(default)]
    reminders_enabled: Sometimes<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    request_id: String,
    id: Uuid,
    revision: i64,
    changes: KpiPatch,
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
struct ReadingAddArgs {
    request_id: String,
    kpi_id: Uuid,
    reading_date: Date,
    value: String,
    note: Option<String>,
    #[serde(default)]
    overwrite: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadingUpdateArgs {
    request_id: String,
    kpi_id: Uuid,
    id: Uuid,
    revision: i64,
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadingRemoveArgs {
    request_id: String,
    kpi_id: Uuid,
    id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetItemInput {
    year: i32,
    period: i32,
    target_value: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TargetsSetArgs {
    request_id: String,
    kpi_id: Uuid,
    items: Vec<TargetItemInput>,
}

fn parse_named_filter(raw: Option<&str>, field: &str, trace_id: &str) -> ToolResult<Option<Named>> {
    match raw {
        None => Ok(None),
        Some(v) => Named::parse(Some(v))
            .map(Some)
            .ok_or_else(|| ToolError::validation(trace_id, field, "invalid")),
    }
}

async fn handle_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: ListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let objective = parse_named_filter(input.objective.as_deref(), "objective", &ctx.trace_id)?;
    let owner = parse_named_filter(input.owner.as_deref(), "owner", &ctx.trace_id)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let query = kpis::KpiQuery {
        view: input.view,
        search: input.q.clone(),
        sort: input.sort,
        objective,
        category: input.category.clone(),
        owner,
        period: input.period,
        viewer,
    };

    let raw_counts = kpis::counts(&query)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let mut counts_map = Map::new();
    for (view, count) in raw_counts {
        if let Ok(Value::String(key)) = serde_json::to_value(view) {
            counts_map.insert(key, json!(count));
        }
    }

    let rows = kpis::list(&query)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_items();
    let items: Vec<Value> = rows.into_iter().map(|r| project_kpi_row(&ctx, r)).collect();

    let filters = json!({
        "view": input.view,
        "q": input.q,
        "sort": input.sort,
        "objective": input.objective,
        "category": input.category,
        "owner": input.owner,
        "period": input.period,
    });
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "kpis_list",
        None,
        None,
        &filters,
        items,
        (input.cursor.as_deref(), limit),
    )?;

    Ok(json!({
        "items": page,
        "next_cursor": next_cursor,
        "counts": counts_map,
    }))
}

async fn handle_get(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let kpi = load_visible_kpi(&ctx, id).await?;

    let input: GetArgs = decode_strict(args, &ctx.trace_id)?;
    check_detail_cursor(input.cursor.as_deref(), input.section.as_deref(), &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    if let Some(sec) = input.section.as_deref()
        && !matches!(sec, "readings" | "targets" | "periods" | "history")
    {
        return Err(ToolError::validation(&ctx.trace_id, "section", "invalid_section"));
    }

    let can_comment = ctx
        .user
        .can(KpiPolicy::comment, &kpi)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let detail = kpis::detail(kpi, &ctx.user, can_comment)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let deleted_at = detail.row.deleted_at;
    let deleted_op_id = detail.row.deleted_op_id;
    let mut obj = project_kpi_row(&ctx, detail.row)
        .as_object()
        .cloned()
        .unwrap_or_default();
    obj.insert("notes".to_owned(), json!(detail.notes));
    obj.insert("deleted_at".to_owned(), json!(deleted_at));
    obj.insert("deleted_op_id".to_owned(), json!(deleted_op_id));
    obj.insert("can_edit".to_owned(), json!(detail.can_edit));
    obj.insert("can_delete".to_owned(), json!(detail.can_delete));
    obj.insert("can_comment".to_owned(), json!(detail.can_comment));
    obj.insert("can_set_targets".to_owned(), json!(detail.can_set_targets));

    let readings: Vec<Value> = detail
        .readings
        .into_iter()
        .map(|r| {
            json!({
                "id": r.id,
                "revision": r.revision,
                "reading_date": r.reading_date.to_string(),
                "value": r.value,
                "note": r.note,
                "future": r.future,
            })
        })
        .collect();
    let targets: Vec<Value> = detail
        .targets
        .into_iter()
        .map(|t| {
            json!({
                "id": t.id,
                "year": t.year,
                "period": t.period,
                "target_value": t.target_value,
            })
        })
        .collect();
    let periods: Vec<Value> = detail
        .periods
        .into_iter()
        .map(|p| {
            json!({
                "year": p.year,
                "period": p.period,
                "value": p.value,
                "target": p.target,
                "achievement": p.achievement,
                "status": p.status,
            })
        })
        .collect();
    let history: Vec<Value> = detail
        .history
        .into_iter()
        .map(|p| {
            json!({
                "year": p.year,
                "period": p.period,
                "value": p.value,
                "target": p.target,
                "achievement": p.achievement,
                "status": p.status,
            })
        })
        .collect();

    match input.section.as_deref() {
        None => {
            let (rp, rn) = paginate_slice(
                &ctx,
                "kpis_get",
                Some(id),
                Some("readings"),
                &json!({}),
                readings,
                (None, limit),
            )?;
            let (tp, tn) = paginate_slice(
                &ctx,
                "kpis_get",
                Some(id),
                Some("targets"),
                &json!({}),
                targets,
                (None, limit),
            )?;
            let (pp, pn) = paginate_slice(
                &ctx,
                "kpis_get",
                Some(id),
                Some("periods"),
                &json!({}),
                periods,
                (None, limit),
            )?;
            let (hp, hn) = paginate_slice(
                &ctx,
                "kpis_get",
                Some(id),
                Some("history"),
                &json!({}),
                history,
                (None, limit),
            )?;
            obj.insert("readings".to_owned(), json!({ "items": rp, "next_cursor": rn }));
            obj.insert("targets".to_owned(), json!({ "items": tp, "next_cursor": tn }));
            obj.insert("periods".to_owned(), json!({ "items": pp, "next_cursor": pn }));
            obj.insert("history".to_owned(), json!({ "items": hp, "next_cursor": hn }));
        }
        Some("readings") => {
            let (p, n) = paginate_slice(
                &ctx,
                "kpis_get",
                Some(id),
                Some("readings"),
                &json!({}),
                readings,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("readings".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        Some("targets") => {
            let (p, n) = paginate_slice(
                &ctx,
                "kpis_get",
                Some(id),
                Some("targets"),
                &json!({}),
                targets,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("targets".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        Some("periods") => {
            let (p, n) = paginate_slice(
                &ctx,
                "kpis_get",
                Some(id),
                Some("periods"),
                &json!({}),
                periods,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("periods".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        Some("history") => {
            let (p, n) = paginate_slice(
                &ctx,
                "kpis_get",
                Some(id),
                Some("history"),
                &json!({}),
                history,
                (input.cursor.as_deref(), limit),
            )?;
            obj.insert("history".to_owned(), json!({ "items": p, "next_cursor": n }));
        }
        _ => {}
    }

    Ok(Value::Object(obj))
}

async fn handle_categories(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let items: Vec<Value> = kpis::categories(viewer)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|c| json!(c))
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "kpis_categories",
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
        .can(KpiPolicy::create, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "KPI creation is forbidden."));
    }

    let input: CreateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let name = normalize_title(&input.name, "name", &ctx.trace_id)?;
    let category = normalize_opt_string(input.category, "category", 100, &ctx.trace_id)?;
    let notes = normalize_opt_string(input.notes, "notes", MAX_TEXT_CHARS, &ctx.trace_id)?;

    if let Some(obj_id) = input.objective_id {
        let ok = Objective::query()
            .filter(Objective::id.eq(obj_id) & Objective::live())
            .exists()
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::validation(&ctx.trace_id, "objective_id", "not_found"));
        }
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

    let digest = canonical_json_digest(&json!({
        "name": &name,
        "unit": input.unit,
        "direction": input.direction,
        "frequency": input.frequency,
        "category": &category,
        "objective_id": input.objective_id,
        "owner_id": input.owner_id,
        "notes": &notes,
        "reminders_enabled": input.reminders_enabled,
    }));

    let new_kpi = kpis::NewKpi {
        name,
        unit: input.unit,
        direction: input.direction,
        frequency: input.frequency,
        category,
        objective_id: input.objective_id,
        owner_id: input.owner_id,
        notes,
        reminders_enabled: input.reminders_enabled,
    };

    run_db_write(&ctx, "kpis_create", request_id, &digest, None, || async {
        let created = kpis::create(&ctx.user, new_kpi)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        Ok(saved_json(request_id, created.id, created.revision))
    })
    .await
}

async fn handle_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let kpi = load_visible_kpi(&ctx, id).await?;
    if !ctx
        .user
        .can(KpiPolicy::update, &kpi)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot edit this KPI's definition.",
        ));
    }

    ensure_nonempty_patch(&args, &ctx.trace_id)?;
    let input: UpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;

    let name = normalize_patch_title(input.changes.name, "name", &ctx.trace_id)?;
    let category = normalize_patch_opt_string(input.changes.category, "category", 100, &ctx.trace_id)?;
    let notes = normalize_patch_opt_string(input.changes.notes, "notes", MAX_TEXT_CHARS, &ctx.trace_id)?;

    if let Some(Some(obj_id)) = input.changes.objective_id.present() {
        let ok = Objective::query()
            .filter(Objective::id.eq(*obj_id) & Objective::live())
            .exists()
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::validation(&ctx.trace_id, "objective_id", "not_found"));
        }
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

    let digest = canonical_json_digest(&json!({
        "id": input.id,
        "revision": input.revision,
        "name": name.present(),
        "unit": input.changes.unit.present(),
        "direction": input.changes.direction.present(),
        "frequency": input.changes.frequency.present(),
        "category": category.present(),
        "objective_id": input.changes.objective_id.present(),
        "owner_id": input.changes.owner_id.present(),
        "notes": notes.present(),
        "reminders_enabled": input.changes.reminders_enabled.present(),
    }));

    let edit = kpis::EditKpi {
        revision: input.revision,
        name,
        unit: input.changes.unit,
        direction: input.changes.direction,
        frequency: input.changes.frequency,
        category,
        objective_id: input.changes.objective_id,
        owner_id: input.changes.owner_id,
        notes,
        reminders_enabled: input.changes.reminders_enabled,
    };

    run_db_write(&ctx, "kpis_update", request_id, &digest, None, || async {
        let ok = kpis::update(&ctx.user, &kpi, edit)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "KPI revision is stale."));
        }
        let rev = Kpi::find(kpi.id)
            .await
            .ok()
            .flatten()
            .map(|k| k.revision)
            .unwrap_or(input.revision);
        Ok(saved_json(request_id, kpi.id, rev))
    })
    .await
}

async fn handle_reorder(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    if !ctx
        .user
        .can(KpiPolicy::reorder, ())
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Reordering KPIs requires full workspace visibility.",
        ));
    }

    let input: ReorderArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    validate_ids(&input.ids, 1, 200, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "ids": &input.ids }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "kpis_reorder".to_owned(),
            title: "Reorder KPIs".to_owned(),
            summary: format!("Reorder {} KPI(s)", input.ids.len()),
            effects: vec!["Changes the scorecard display order of the selected KPIs.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "kpis_reorder", request_id, &digest, Some(approval), || async {
        let ok = kpis::reorder(&ctx.user, &input.ids)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(
                &ctx.trace_id,
                "One or more KPIs are no longer live.",
            ));
        }
        Ok(ack_json(request_id))
    })
    .await
}

async fn handle_delete(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let kpi = load_visible_kpi(&ctx, id).await?;
    if !ctx
        .user
        .can(KpiPolicy::delete, &kpi)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot delete this KPI."));
    }

    let input: VersionArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "kpi".to_owned(),
            id: kpi.id,
            revision: kpi.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "kpis_delete".to_owned(),
            title: "Move KPI to trash".to_owned(),
            summary: format!("Move KPI \"{}\" to trash", kpi.name),
            effects: vec!["Moves the KPI, its readings, and its targets to trash.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "kpis_delete", request_id, &digest, Some(approval), || async {
        let op = str::uuid7();
        let ok = kpis::delete(&ctx.user, &kpi, input.revision, op)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "KPI revision is stale."));
        }
        Ok(removed_json(request_id, kpi.id, input.revision + 1, op))
    })
    .await
}

async fn handle_restore(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let kpi = load_visible_kpi(&ctx, id).await?;
    if !ctx
        .user
        .can(KpiPolicy::restore, &kpi)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(&ctx.trace_id, "You cannot restore this KPI."));
    }

    let input: RestoreArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id, "revision": input.revision, "op": input.op }));

    run_db_write(&ctx, "kpis_restore", request_id, &digest, None, || async {
        let ok = kpis::restore(&ctx.user, &kpi, input.revision, input.op)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "KPI revision or op is stale."));
        }
        Ok(saved_json(request_id, kpi.id, input.revision + 1))
    })
    .await
}

async fn handle_readings_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let kpi_id = extract_routing_uuid(&args, "kpi_id", &ctx.trace_id)?;
    let kpi = load_visible_kpi(&ctx, kpi_id).await?;
    let input: ChildListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;

    let detail = kpis::detail(kpi, &ctx.user, false)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let items: Vec<Value> = detail
        .readings
        .into_iter()
        .map(|r| {
            json!({
                "id": r.id,
                "revision": r.revision,
                "reading_date": r.reading_date.to_string(),
                "value": r.value,
                "note": r.note,
                "future": r.future,
            })
        })
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "kpi_readings_list",
        Some(kpi_id),
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_reading_add(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let kpi_id = extract_routing_uuid(&args, "kpi_id", &ctx.trace_id)?;
    let kpi = load_visible_kpi(&ctx, kpi_id).await?;
    if !ctx
        .user
        .can(KpiPolicy::record_reading, &kpi)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot record readings for this KPI.",
        ));
    }

    let input: ReadingAddArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let value = parse_bounded_decimal(&input.value, "value", &ctx.trace_id)?;
    let norm_val = normalize_decimal_str(&input.value).unwrap_or_else(|| value.to_string());
    let note = normalize_opt_string(input.note, "note", 2_000, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "kpi_id": input.kpi_id,
        "reading_date": input.reading_date.to_string(),
        "value": &norm_val,
        "note": &note,
        "overwrite": input.overwrite,
    }));

    // When overwrite=true, bind approval to the observed reading ID and revision (from an existing
    // approval if retrying, or from the live row if opening a new approval).
    let (approval, expected_overwrite) = if input.overwrite {
        let prior_approval = McpApproval::first_where(
            McpApproval::grant_id.eq(ctx.principal.grant_id)
                & McpApproval::tool.eq("kpi_readings_add")
                & McpApproval::request_id.eq(request_id),
        )
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

        let observed = if let Some(prior) = prior_approval {
            let versions: Vec<AffectedVersion> = serde_json::from_value(prior.affected_versions).unwrap_or_default();
            versions
                .into_iter()
                .find(|v| v.kind == "kpi_reading")
                .map(|v| (v.id, v.revision))
        } else {
            KpiReading::first_where(
                KpiReading::kpi_id.eq(kpi.id) & KpiReading::reading_date.eq(input.reading_date) & KpiReading::live(),
            )
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            .map(|r| (r.id, r.revision))
        };

        let Some((id, revision)) = observed else {
            return Err(ToolError::validation(&ctx.trace_id, "overwrite", "reading_required"));
        };

        let spec = ApprovalSpec {
            affected_versions: vec![AffectedVersion {
                kind: "kpi_reading".to_owned(),
                id,
                revision,
            }],
            review: ApprovalReviewPayload {
                tool: "kpi_readings_add".to_owned(),
                title: "Overwrite KPI reading".to_owned(),
                summary: format!(
                    "Overwrite reading on {} for KPI \"{}\" with value {}",
                    input.reading_date, kpi.name, norm_val
                ),
                effects: vec!["Replaces the existing KPI reading value for this date.".to_owned()],
                browser_executes: false,
                user_create: None,
            },
        };
        (Some(spec), observed)
    } else {
        (None, None)
    };

    run_db_write(&ctx, "kpi_readings_add", request_id, &digest, approval, || async {
        match kpis::add_reading_checked(
            &ctx.user,
            &kpi,
            input.reading_date,
            value.clone(),
            note.clone(),
            input.overwrite,
            expected_overwrite,
        )
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            kpis::ReadingWrite::Done { id, revision } => Ok(saved_json(request_id, id, revision)),
            kpis::ReadingWrite::Duplicate => Err(ToolError::duplicate(
                &ctx.trace_id,
                "A reading already exists for this date. Ask the user before requesting overwrite=true.",
            )),
            kpis::ReadingWrite::Stale => Err(ToolError::conflict(
                &ctx.trace_id,
                "The target KPI reading changed or was removed after approval.",
            )),
        }
    })
    .await
}

async fn handle_reading_update(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let kpi_id = extract_routing_uuid(&args, "kpi_id", &ctx.trace_id)?;
    let reading_id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let kpi = load_visible_kpi(&ctx, kpi_id).await?;
    let Some(reading) =
        KpiReading::first_where(KpiReading::id.eq(reading_id) & KpiReading::kpi_id.eq(kpi.id) & KpiReading::live())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(KpiPolicy::record_reading, &kpi)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot edit readings for this KPI.",
        ));
    }

    let input: ReadingUpdateArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let note = normalize_opt_string(input.note, "note", 2_000, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({
        "kpi_id": input.kpi_id,
        "id": input.id,
        "revision": input.revision,
        "note": &note,
    }));

    run_db_write(&ctx, "kpi_readings_update", request_id, &digest, None, || async {
        match kpis::edit_reading(&ctx.user, &kpi, &reading, input.revision, Some(note.clone()))
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            kpis::ReadingWrite::Done { id, revision } => Ok(saved_json(request_id, id, revision)),
            _ => Err(ToolError::conflict(&ctx.trace_id, "Reading revision is stale.")),
        }
    })
    .await
}

async fn handle_reading_remove(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let kpi_id = extract_routing_uuid(&args, "kpi_id", &ctx.trace_id)?;
    let reading_id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let kpi = load_visible_kpi(&ctx, kpi_id).await?;
    let Some(reading) =
        KpiReading::first_where(KpiReading::id.eq(reading_id) & KpiReading::kpi_id.eq(kpi.id) & KpiReading::live())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };
    if !ctx
        .user
        .can(KpiPolicy::record_reading, &kpi)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "You cannot remove readings for this KPI.",
        ));
    }

    let input: ReadingRemoveArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "kpi_id": input.kpi_id, "id": input.id }));

    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "kpi_reading".to_owned(),
            id: reading.id,
            revision: reading.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "kpi_readings_remove".to_owned(),
            title: "Remove KPI reading".to_owned(),
            summary: format!("Remove reading on {} from KPI \"{}\"", reading.reading_date, kpi.name),
            effects: vec!["Deletes this KPI reading and recalculates KPI status.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "kpi_readings_remove",
        request_id,
        &digest,
        Some(approval),
        || async {
            kpis::remove_reading(&ctx.user, &kpi, &reading)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            Ok(ack_json(request_id))
        },
    )
    .await
}

async fn handle_targets_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let kpi_id = extract_routing_uuid(&args, "kpi_id", &ctx.trace_id)?;
    let kpi = load_visible_kpi(&ctx, kpi_id).await?;
    let input: ChildListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;

    let detail = kpis::detail(kpi, &ctx.user, false)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let items: Vec<Value> = detail
        .targets
        .into_iter()
        .map(|t| {
            json!({
                "id": t.id,
                "year": t.year,
                "period": t.period,
                "target_value": t.target_value,
            })
        })
        .collect();
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "kpi_targets_list",
        Some(kpi_id),
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;
    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

async fn handle_targets_set(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let kpi_id = extract_routing_uuid(&args, "kpi_id", &ctx.trace_id)?;
    let kpi = load_visible_kpi(&ctx, kpi_id).await?;
    if !ctx
        .user
        .can(KpiPolicy::set_targets, &kpi)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::forbidden(
            &ctx.trace_id,
            "Only the KPI creator or an administrator can set targets on an owned KPI.",
        ));
    }

    // Verify every item explicitly supplies `target_value` (null clears; omission is invalid per §6).
    if let Some(Value::Array(raw_items)) = args.get("items") {
        for raw in raw_items {
            if !raw.as_object().is_some_and(|obj| obj.contains_key("target_value")) {
                return Err(ToolError::validation(&ctx.trace_id, "items.target_value", "required"));
            }
        }
    }

    let input: TargetsSetArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    if input.items.is_empty() || input.items.len() > 40 {
        return Err(ToolError::validation(&ctx.trace_id, "items", "out_of_range"));
    }

    let max_period = kpi.frequency.periods_per_year();
    let mut seen = HashSet::new();
    let mut changes = Vec::with_capacity(input.items.len());
    let mut norm_items = Vec::with_capacity(input.items.len());

    for item in input.items {
        if !(1900..=2999).contains(&item.year) {
            return Err(ToolError::validation(&ctx.trace_id, "items.year", "out_of_range"));
        }
        if item.period < 1 || item.period > max_period {
            return Err(ToolError::validation(&ctx.trace_id, "items.period", "outside_cadence"));
        }
        if !seen.insert((item.year, item.period)) {
            return Err(ToolError::validation(&ctx.trace_id, "items", "repeated_period"));
        }

        let (dec_val, norm_str) = match item.target_value {
            None => (None, None),
            Some(raw) => {
                let dec = parse_bounded_decimal(&raw, "items.target_value", &ctx.trace_id)?;
                let norm = normalize_decimal_str(&raw).unwrap_or_else(|| dec.to_string());
                (Some(dec), Some(norm))
            }
        };

        norm_items.push(json!({
            "year": item.year,
            "period": item.period,
            "target_value": norm_str,
        }));
        changes.push(TargetChange {
            year: item.year,
            period: item.period,
            target_value: dec_val,
        });
    }

    let digest = canonical_json_digest(&json!({ "kpi_id": input.kpi_id, "items": norm_items }));
    let approval = ApprovalSpec {
        affected_versions: vec![AffectedVersion {
            kind: "kpi".to_owned(),
            id: kpi.id,
            revision: kpi.revision,
        }],
        review: ApprovalReviewPayload {
            tool: "kpi_targets_set".to_owned(),
            title: "Set KPI targets".to_owned(),
            summary: format!("Update {} target period(s) on KPI \"{}\"", changes.len(), kpi.name),
            effects: vec![
                "Sets or clears the specified period targets without changing unmentioned periods.".to_owned(),
            ],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(&ctx, "kpi_targets_set", request_id, &digest, Some(approval), || async {
        match kpis::set_targets(&ctx.user, &kpi, changes)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            kpis::TargetsWrite::Done => Ok(ack_json(request_id)),
            kpis::TargetsWrite::OutsideCadence => {
                Err(ToolError::validation(&ctx.trace_id, "items.period", "outside_cadence"))
            }
            kpis::TargetsWrite::Repeated => Err(ToolError::validation(&ctx.trace_id, "items", "repeated_period")),
        }
    })
    .await
}

fn meta_s() -> Value {
    nested_object(
        vec![
            ("current", nullable(num_s())),
            ("current_date", nullable(date_s())),
            ("value", nullable(num_s())),
            ("percent_change", nullable(num_s())),
            ("effective_target", nullable(num_s())),
            ("status", enum_s(STATUSES)),
            ("achievement", nullable(num_s())),
        ],
        &[
            "current",
            "current_date",
            "value",
            "percent_change",
            "effective_target",
            "status",
            "achievement",
        ],
    )
}

pub fn kpi_row_schema() -> Value {
    nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", str_s(None, None)),
            ("unit", enum_s(UNITS)),
            ("direction", enum_s(DIRECTIONS)),
            ("frequency", enum_s(FREQUENCIES)),
            ("category", nullable(str_s(None, None))),
            ("objective_id", nullable(uuid_s())),
            ("objective_name", nullable(str_s(None, None))),
            ("objective_deleted", bool_s()),
            ("owner", nullable(choice_s())),
            ("reminders_enabled", bool_s()),
            ("sort_order", int_s(None, None)),
            ("meta", meta_s()),
        ],
        &[
            "id",
            "revision",
            "name",
            "unit",
            "direction",
            "frequency",
            "category",
            "objective_id",
            "objective_name",
            "objective_deleted",
            "owner",
            "reminders_enabled",
            "sort_order",
            "meta",
        ],
    )
}

fn reading_s() -> Value {
    nested_object(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("reading_date", date_s()),
            ("value", num_s()),
            ("note", nullable(str_s(None, None))),
            ("future", bool_s()),
        ],
        &["id", "revision", "reading_date", "value", "note", "future"],
    )
}

fn target_s() -> Value {
    nested_object(
        vec![
            ("id", uuid_s()),
            ("year", int_s(Some(1900), Some(2999))),
            ("period", int_s(Some(1), Some(12))),
            ("target_value", num_s()),
        ],
        &["id", "year", "period", "target_value"],
    )
}

fn measure_s() -> Value {
    nested_object(
        vec![
            ("year", int_s(Some(1900), Some(2999))),
            ("period", int_s(Some(1), Some(12))),
            ("value", nullable(num_s())),
            ("target", nullable(num_s())),
            ("achievement", nullable(num_s())),
            ("status", enum_s(STATUSES)),
        ],
        &["year", "period", "value", "target", "achievement", "status"],
    )
}

fn named_s() -> Value {
    json!({ "anyOf": [uuid_s(), { "const": "none" }] })
}

fn list_in() -> JsonObject {
    let mut props = page_props();
    props.push(("view", enum_s(KPI_VIEWS)));
    props.push(("q", str_s(None, Some(200))));
    props.push(("sort", enum_s(&["attention", "status", "name", "change"])));
    props.push(("objective", named_s()));
    props.push(("category", str_s(None, Some(100))));
    props.push(("owner", named_s()));
    props.push(("period", enum_s(&["previous", "next"])));
    object_schema(props, &[])
}

fn get_in() -> JsonObject {
    let mut props = page_props();
    props.push(("id", uuid_s()));
    props.push(("section", enum_s(&["readings", "targets", "periods", "history"])));
    object_schema(props, &["id"])
}

fn get_out() -> JsonObject {
    object_schema(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", str_s(None, None)),
            ("unit", enum_s(UNITS)),
            ("direction", enum_s(DIRECTIONS)),
            ("frequency", enum_s(FREQUENCIES)),
            ("category", nullable(str_s(None, None))),
            ("objective_id", nullable(uuid_s())),
            ("objective_name", nullable(str_s(None, None))),
            ("objective_deleted", bool_s()),
            ("owner", nullable(choice_s())),
            ("reminders_enabled", bool_s()),
            ("sort_order", int_s(None, None)),
            ("meta", meta_s()),
            ("notes", nullable(text_s())),
            ("deleted_at", nullable(time_s())),
            ("deleted_op_id", nullable(uuid_s())),
            ("can_edit", bool_s()),
            ("can_delete", bool_s()),
            ("can_comment", bool_s()),
            ("can_set_targets", bool_s()),
            ("readings", page_of_val(reading_s())),
            ("targets", page_of_val(target_s())),
            ("periods", page_of_val(measure_s())),
            ("history", page_of_val(measure_s())),
        ],
        &[
            "id",
            "revision",
            "name",
            "unit",
            "direction",
            "frequency",
            "can_edit",
            "can_delete",
            "can_comment",
            "can_set_targets",
        ],
    )
}

fn create_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("name", title_s()),
            ("unit", enum_s(UNITS)),
            ("direction", enum_s(DIRECTIONS)),
            ("frequency", enum_s(FREQUENCIES)),
            ("category", nullable(str_s(None, Some(100)))),
            ("objective_id", nullable(uuid_s())),
            ("owner_id", nullable(uuid_s())),
            ("notes", nullable(text_s())),
            ("reminders_enabled", bool_s()),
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
                    ("unit", enum_s(UNITS)),
                    ("direction", enum_s(DIRECTIONS)),
                    ("frequency", enum_s(FREQUENCIES)),
                    ("category", nullable(str_s(None, Some(100)))),
                    ("objective_id", nullable(uuid_s())),
                    ("owner_id", nullable(uuid_s())),
                    ("notes", nullable(text_s())),
                    ("reminders_enabled", bool_s()),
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

fn kpi_child_list_in() -> JsonObject {
    let mut props = page_props();
    props.push(("kpi_id", uuid_s()));
    object_schema(props, &["kpi_id"])
}

fn reading_add_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("kpi_id", uuid_s()),
            ("reading_date", date_s()),
            ("value", dec_s()),
            ("note", nullable(str_s(None, Some(2000)))),
            ("overwrite", bool_s()),
        ],
        &["request_id", "kpi_id", "reading_date", "value"],
    )
}

fn reading_update_in() -> JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("kpi_id", uuid_s()),
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("note", nullable(str_s(None, Some(2000)))),
        ],
        &["request_id", "kpi_id", "id", "revision", "note"],
    )
}

fn reading_remove_in() -> JsonObject {
    object_schema(
        vec![("request_id", uuid_s()), ("kpi_id", uuid_s()), ("id", uuid_s())],
        &["request_id", "kpi_id", "id"],
    )
}

fn targets_set_in() -> JsonObject {
    let item = nested_object(
        vec![
            ("year", int_s(Some(1900), Some(2999))),
            ("period", int_s(Some(1), Some(12))),
            ("target_value", nullable(dec_s())),
        ],
        &["year", "period", "target_value"],
    );
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("kpi_id", uuid_s()),
            ("items", array_s(item, Some(1), Some(40))),
        ],
        &["request_id", "kpi_id", "items"],
    )
}
