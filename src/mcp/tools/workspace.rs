use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actions::{home, search, settings};
use crate::config::mcp::McpDomain;
use crate::mcp::McpRequestContext;
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::registry::{ToolScopeTier, ToolSpec};
use crate::mcp::schema::{
    array_s, bool_s, choice_s, date_s, enum_s, int_s, link_s, nested_object, nullable, num_s, object_schema, str_s,
    uuid_s,
};
use crate::mcp::tools::common::decode_strict;
use crate::support::tasks::today;

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "search",
            title: "Search workspace",
            description: "Search across allowed Enan modules (tasks, notes, people, committees, KPIs) with Arabic/English normalization and round-robin ranking.",
            domain: McpDomain::Workspace,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: search_in,
            output_schema: search_out,
            handler: |ctx, args| Box::pin(handle_search(ctx, args)),
        },
        ToolSpec {
            name: "home_get",
            title: "Get home dashboard",
            description: "Get the scoped Home summary: task bands (overdue, today, week, waiting), attention KPIs, and pending committee decisions.",
            domain: McpDomain::Workspace,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: crate::mcp::schema::empty_input_schema,
            output_schema: home_out,
            handler: |ctx, args| Box::pin(handle_home_get(ctx, args)),
        },
        ToolSpec {
            name: "workspace_get",
            title: "Get workspace metadata",
            description: "Get workspace name, configured IANA timezone, and today's calendar date in the workspace timezone.",
            domain: McpDomain::Workspace,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: crate::mcp::schema::empty_input_schema,
            output_schema: workspace_out,
            handler: |ctx, args| Box::pin(handle_workspace_get(ctx, args)),
        },
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchArgs {
    q: String,
    limit: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyArgs {}

async fn handle_search(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: SearchArgs = decode_strict(args, &ctx.trace_id)?;
    if input.q.chars().count() > 200 {
        return Err(ToolError::validation(&ctx.trace_id, "q", "max_length"));
    }
    let limit = match input.limit {
        None => 20usize,
        Some(v) if (1..=20).contains(&v) => v as usize,
        Some(_) => return Err(ToolError::validation(&ctx.trace_id, "limit", "out_of_range")),
    };

    let mut result = search::search(&ctx.user, &input.q, limit)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    result.hits.retain(|hit| match hit.module {
        "tasks" => ctx.allows_domain(McpDomain::Tasks),
        "notes" => ctx.allows_domain(McpDomain::Notes),
        "people" => ctx.allows_domain(McpDomain::People),
        "committees" => ctx.allows_domain(McpDomain::Committees),
        "kpis" => ctx.allows_domain(McpDomain::Kpis),
        _ => false,
    });

    let hits: Vec<Value> = result
        .hits
        .into_iter()
        .map(|h| {
            json!({
                "id": h.id,
                "title": h.title,
                "module": h.module,
                "subtitle": h.subtitle,
                "href": h.href,
                "rank": h.rank,
            })
        })
        .collect();

    Ok(json!({
        "hits": hits,
        "unavailable": result.unavailable,
    }))
}

async fn handle_home_get(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let _: EmptyArgs = decode_strict(args, &ctx.trace_id)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let summary = home::summary(viewer)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let mut out = Map::new();

    if ctx.allows_domain(McpDomain::Tasks) {
        let project_task = |row: crate::actions::tasks::TaskRow| crate::mcp::tools::tasks::project_task_row(&ctx, row);
        out.insert(
            "tasks".to_owned(),
            json!({
                "overdue": {
                    "count": summary.tasks.overdue.count,
                    "stale": summary.tasks.overdue.stale,
                    "items": summary.tasks.overdue.items.into_iter().map(&project_task).collect::<Vec<_>>(),
                },
                "today": {
                    "count": summary.tasks.today.count,
                    "stale": summary.tasks.today.stale,
                    "items": summary.tasks.today.items.into_iter().map(&project_task).collect::<Vec<_>>(),
                },
                "week": summary.tasks.week.into_iter().map(|d| json!({
                    "date": d.date.to_string(),
                    "count": d.count,
                })).collect::<Vec<_>>(),
                "waiting": {
                    "count": summary.tasks.waiting.count,
                    "items": summary.tasks.waiting.items.into_iter().map(&project_task).collect::<Vec<_>>(),
                },
            }),
        );
    }

    if ctx.allows_domain(McpDomain::Kpis) {
        out.insert(
            "kpis".to_owned(),
            json!({
                "count": summary.kpis.count,
                "items": summary.kpis.items.into_iter().map(|k| crate::mcp::tools::kpis::project_kpi_row(&ctx, k)).collect::<Vec<_>>(),
            }),
        );
    }

    if ctx.allows_domain(McpDomain::Committees) {
        out.insert(
            "decisions".to_owned(),
            json!({
                "count": summary.decisions.count,
                "items": summary.decisions.items.into_iter().map(|d| json!({
                    "id": d.id,
                    "title": d.title,
                    "decision_date": d.decision_date.to_string(),
                    "committee_id": d.committee_id,
                    "committee_name": d.committee_name,
                })).collect::<Vec<_>>(),
            }),
        );
    }

    Ok(Value::Object(out))
}

async fn handle_workspace_get(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let _: EmptyArgs = decode_strict(args, &ctx.trace_id)?;
    let name = settings::text("workspace.name")
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let timezone = settings::text("workspace.timezone")
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let today_date = today().map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    Ok(json!({
        "name": name,
        "timezone": timezone,
        "today": today_date.to_string(),
    }))
}

fn search_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![("q", str_s(None, Some(200))), ("limit", int_s(Some(1), Some(20)))],
        &["q"],
    )
}

fn search_out() -> rmcp::model::JsonObject {
    let hit = nested_object(
        vec![
            ("id", uuid_s()),
            ("title", str_s(None, None)),
            ("module", enum_s(&["tasks", "notes", "people", "committees", "kpis"])),
            ("subtitle", nullable(str_s(None, None))),
            ("href", str_s(None, None)),
            ("rank", json!({ "type": "integer", "enum": [0, 1] })),
        ],
        &["id", "title", "module", "subtitle", "href", "rank"],
    );
    object_schema(
        vec![
            ("hits", array_s(hit, None, None)),
            ("unavailable", array_s(str_s(None, None), None, None)),
        ],
        &["hits", "unavailable"],
    )
}

fn home_out() -> rmcp::model::JsonObject {
    let task_item = crate::mcp::tools::tasks::task_or_limited_schema();
    let band = nested_object(
        vec![
            ("count", int_s(Some(0), None)),
            ("stale", int_s(Some(0), None)),
            ("items", array_s(task_item.clone(), None, None)),
        ],
        &["count", "stale", "items"],
    );
    let week_day = nested_object(
        vec![("date", date_s()), ("count", int_s(Some(0), None))],
        &["date", "count"],
    );
    let waiting = nested_object(
        vec![
            ("count", int_s(Some(0), None)),
            ("items", array_s(task_item, None, None)),
        ],
        &["count", "items"],
    );
    let home_tasks = nested_object(
        vec![
            ("overdue", band.clone()),
            ("today", band),
            ("week", array_s(week_day, None, None)),
            ("waiting", waiting),
        ],
        &["overdue", "today", "week", "waiting"],
    );
    let kpi_item = crate::mcp::tools::kpis::kpi_row_schema();
    let kpis = nested_object(
        vec![
            ("count", int_s(Some(0), None)),
            ("items", array_s(kpi_item, None, None)),
        ],
        &["count", "items"],
    );
    let pending = nested_object(
        vec![
            ("id", uuid_s()),
            ("title", str_s(None, None)),
            ("decision_date", date_s()),
            ("committee_id", uuid_s()),
            ("committee_name", str_s(None, None)),
        ],
        &["id", "title", "decision_date", "committee_id", "committee_name"],
    );
    let decisions = nested_object(
        vec![("count", int_s(Some(0), None)), ("items", array_s(pending, None, None))],
        &["count", "items"],
    );

    // Optional when a grant excludes the corresponding domain.
    let _ = (bool_s, choice_s, link_s, num_s);
    object_schema(
        vec![("tasks", home_tasks), ("kpis", kpis), ("decisions", decisions)],
        &[],
    )
}

fn workspace_out() -> rmcp::model::JsonObject {
    object_schema(
        vec![
            ("name", str_s(None, None)),
            ("timezone", str_s(None, None)),
            ("today", date_s()),
        ],
        &["name", "timezone", "today"],
    )
}
