use laravel::auth::Authorizable;
use laravel::str::Uuid;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actions::notifications::{self, FeedQuery, KindGroup};
use crate::config::mcp::McpDomain;
use crate::mcp::McpRequestContext;
use crate::mcp::approvals::{ApprovalReviewPayload, ApprovalSpec};
use crate::mcp::cursors::{paginate_slice, parse_limit};
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::receipts::{canonical_json_digest, run_db_write};
use crate::mcp::registry::{ToolScopeTier, ToolSpec};
use crate::mcp::schema::{
    ack_schema, array_s, bool_s, counted_schema, empty_input_schema, enum_s, int_s, nested_object, nullable,
    object_schema, page_props, str_s, time_s, uuid_s,
};
use crate::mcp::tools::common::{ack_json, counted_json, decode_strict, extract_routing_uuid, parse_request_id};
use crate::models::{Notification, NotificationPolicy};

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "notifications_list",
            title: "List notifications",
            description: "List the signed-in user's notifications with optional unread and kind group filters.",
            domain: McpDomain::Notifications,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: list_in,
            output_schema: list_out,
            handler: |ctx, args| Box::pin(handle_list(ctx, args)),
        },
        ToolSpec {
            name: "notifications_unread_count",
            title: "Get unread notifications count",
            description: "Get the count of unread notifications for the signed-in user.",
            domain: McpDomain::Notifications,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: empty_input_schema,
            output_schema: unread_out,
            handler: |ctx, args| Box::pin(handle_unread_count(ctx, args)),
        },
        ToolSpec {
            name: "notifications_mark_read",
            title: "Mark notification read",
            description: "Mark one of the signed-in user's notifications as read.",
            domain: McpDomain::Notifications,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: mark_read_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_mark_read(ctx, args)),
        },
        ToolSpec {
            name: "notifications_mark_all_read",
            title: "Mark all notifications read",
            description: "Mark all of the signed-in user's unread notifications (or one kind group) as read (requires browser approval).",
            domain: McpDomain::Notifications,
            extra_domains: &[],
            tier: ToolScopeTier::W,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: mark_all_in,
            output_schema: counted_schema,
            handler: |ctx, args| Box::pin(handle_mark_all_read(ctx, args)),
        },
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    cursor: Option<String>,
    limit: Option<i64>,
    #[serde(default)]
    unread: bool,
    #[serde(default)]
    kind: KindGroup,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MarkReadArgs {
    request_id: String,
    id: Uuid,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MarkAllArgs {
    request_id: String,
    #[serde(default)]
    kind: KindGroup,
}

async fn handle_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: ListArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let feed = notifications::feed(
        &ctx.user,
        FeedQuery {
            unread: input.unread,
            group: input.kind,
        },
    )
    .await
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let items: Vec<Value> = feed
        .items
        .into_iter()
        .map(|n| {
            json!({
                "id": n.id,
                "kind": n.kind,
                "title": n.title,
                "actor": n.actor,
                "created_at": n.created_at,
                "read": n.read,
            })
        })
        .collect();

    let filters = json!({ "unread": input.unread, "kind": input.kind });
    let (page, next_cursor) = paginate_slice(
        &ctx,
        "notifications_list",
        None,
        None,
        &filters,
        items,
        (input.cursor.as_deref(), limit),
    )?;

    Ok(json!({
        "items": page,
        "next_cursor": next_cursor,
        "unread": feed.unread,
        "total": feed.total,
    }))
}

async fn handle_unread_count(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let _: EmptyArgs = decode_strict(args, &ctx.trace_id)?;
    let viewer = ctx
        .viewer_scope()
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    let unread = notifications::unread_count(ctx.user.id, viewer)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
    Ok(json!({ "unread": unread }))
}

async fn handle_mark_read(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let id = extract_routing_uuid(&args, "id", &ctx.trace_id)?;
    let Some(notification) = Notification::find(id)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    else {
        return Err(ToolError::not_found(&ctx.trace_id));
    };

    // Policy check before decoding full input; hidden or foreign notifications return identical not_found.
    if !ctx
        .user
        .can(NotificationPolicy::read, &notification)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
    {
        return Err(ToolError::not_found(&ctx.trace_id));
    }

    let input: MarkReadArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "id": input.id }));

    run_db_write(&ctx, "notifications_mark_read", request_id, &digest, None, || async {
        match notifications::mark_read(&ctx.user, &notification).await {
            Ok(()) => Ok(ack_json(request_id)),
            Err(_) => Err(ToolError::not_found(&ctx.trace_id)),
        }
    })
    .await
}

async fn handle_mark_all_read(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: MarkAllArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let digest = canonical_json_digest(&json!({ "kind": input.kind }));

    let approval = ApprovalSpec {
        affected_versions: Vec::new(),
        review: ApprovalReviewPayload {
            tool: "notifications_mark_all_read".to_owned(),
            title: "Mark notifications read".to_owned(),
            summary: format!("Mark all unread notifications in {:?} as read", input.kind),
            effects: vec!["Marks matching unread notifications for your account as read.".to_owned()],
            browser_executes: false,
            user_create: None,
        },
    };

    run_db_write(
        &ctx,
        "notifications_mark_all_read",
        request_id,
        &digest,
        Some(approval),
        || async {
            let affected = notifications::mark_all_read(&ctx.user, input.kind)
                .await
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
            Ok(counted_json(request_id, affected))
        },
    )
    .await
}

fn list_in() -> rmcp::model::JsonObject {
    let mut props = page_props();
    props.push(("unread", bool_s()));
    props.push(("kind", enum_s(&["all", "tasks", "notes", "kpis", "comments"])));
    object_schema(props, &[])
}

fn list_out() -> rmcp::model::JsonObject {
    let notice = nested_object(
        vec![
            ("id", uuid_s()),
            (
                "kind",
                enum_s(&[
                    "task.assigned",
                    "task.due_today",
                    "task.overdue",
                    "task.snooze_ended",
                    "note.mentioned",
                    "comment.mentioned",
                    "kpi.off_target",
                    "kpi.reading_due",
                ]),
            ),
            ("title", str_s(None, None)),
            ("actor", nullable(str_s(None, None))),
            ("created_at", time_s()),
            ("read", bool_s()),
        ],
        &["id", "kind", "title", "actor", "created_at", "read"],
    );
    object_schema(
        vec![
            ("items", array_s(notice, None, None)),
            ("next_cursor", nullable(str_s(None, None))),
            ("unread", int_s(Some(0), None)),
            ("total", int_s(Some(0), None)),
        ],
        &["items", "next_cursor", "unread", "total"],
    )
}

fn unread_out() -> rmcp::model::JsonObject {
    object_schema(vec![("unread", int_s(Some(0), None))], &["unread"])
}

fn mark_read_in() -> rmcp::model::JsonObject {
    object_schema(vec![("request_id", uuid_s()), ("id", uuid_s())], &["request_id", "id"])
}

fn mark_all_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("kind", enum_s(&["all", "tasks", "notes", "kpis", "comments"])),
        ],
        &["request_id"],
    )
}
