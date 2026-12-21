use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actions::{account, settings};
use crate::config::mcp::McpDomain;
use crate::mcp::McpRequestContext;
use crate::mcp::cursors::{paginate_slice, parse_limit};
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::receipts::{canonical_json_digest, run_db_write};
use crate::mcp::registry::{ToolScopeTier, ToolSpec};
use crate::mcp::schema::{
    ack_schema, array_s, choice_s, empty_input_schema, enum_s, int_s, nested_object, nullable, object_schema,
    page_of_schema, page_only_input_schema, saved_schema, str_s, time_s, uuid_s,
};
use crate::mcp::tools::common::{ack_json, decode_strict, parse_request_id, saved_json};

pub fn specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "account_get",
            title: "Get signed-in account",
            description: "Get the signed-in user's profile, revision, linked directory person, and personal preferences.",
            domain: McpDomain::Account,
            extra_domains: &[],
            tier: ToolScopeTier::R,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: empty_input_schema,
            output_schema: account_get_out,
            handler: |ctx, args| Box::pin(handle_get(ctx, args)),
        },
        ToolSpec {
            name: "account_rename",
            title: "Rename signed-in account",
            description: "Update the signed-in user's own display name.",
            domain: McpDomain::Account,
            extra_domains: &[],
            tier: ToolScopeTier::P,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: rename_in,
            output_schema: saved_schema,
            handler: |ctx, args| Box::pin(handle_rename(ctx, args)),
        },
        ToolSpec {
            name: "account_set_preference",
            title: "Set personal preference",
            description: "Set or reset (null) one personal preference: user.locale (en/ar), user.theme (dark/light), or user.numerals (western/arabic).",
            domain: McpDomain::Account,
            extra_domains: &[],
            tier: ToolScopeTier::P,
            read_only: false,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: pref_in,
            output_schema: ack_schema,
            handler: |ctx, args| Box::pin(handle_set_preference(ctx, args)),
        },
        ToolSpec {
            name: "account_sessions_list",
            title: "List account sessions",
            description: "List the signed-in user's active browser sessions (redacted to last activity timestamps only).",
            domain: McpDomain::Account,
            extra_domains: &[],
            tier: ToolScopeTier::P,
            read_only: true,
            destructive: false,
            idempotent: true,
            open_world: false,
            admin_only: false,
            input_schema: page_only_input_schema,
            output_schema: sessions_out,
            handler: |ctx, args| Box::pin(handle_sessions_list(ctx, args)),
        },
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenameArgs {
    request_id: String,
    revision: i64,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PrefArgs {
    request_id: String,
    key: String,
    value: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageArgs {
    cursor: Option<String>,
    limit: Option<i64>,
}

async fn handle_get(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let _: EmptyArgs = decode_strict(args, &ctx.trace_id)?;
    let person = if ctx.allows_domain(McpDomain::People) {
        account::person(&ctx.user)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
            .map(|p| json!({ "id": p.id, "name": p.name }))
    } else {
        None
    };

    let preferences: Vec<Value> = account::preferences(&ctx.user)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|p| json!({ "key": p.key, "value": p.value }))
        .collect();

    Ok(json!({
        "id": ctx.user.id,
        "revision": ctx.user.revision,
        "name": ctx.user.name,
        "person": person,
        "preferences": preferences,
    }))
}

async fn handle_rename(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: RenameArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;
    let trimmed = input.name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 200 {
        return Err(ToolError::validation(&ctx.trace_id, "name", "invalid_length"));
    }
    let name = trimmed.to_owned();
    let digest = canonical_json_digest(&json!({ "revision": input.revision, "name": &name }));

    run_db_write(&ctx, "account_rename", request_id, &digest, None, || async {
        let ok = account::rename(&ctx.user, input.revision, &name)
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;
        if !ok {
            return Err(ToolError::conflict(&ctx.trace_id, "Account revision is stale."));
        }
        Ok(saved_json(request_id, ctx.user.id, input.revision + 1))
    })
    .await
}

async fn handle_set_preference(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: PrefArgs = decode_strict(args, &ctx.trace_id)?;
    let request_id = parse_request_id(&input.request_id, &ctx.trace_id)?;

    if !matches!(input.key.as_str(), "user.locale" | "user.theme" | "user.numerals") {
        return Err(ToolError::validation(&ctx.trace_id, "key", "unknown_key"));
    }

    let val_json = input.value.as_ref().map(|v| Value::String(v.trim().to_owned()));
    let digest = canonical_json_digest(&json!({ "key": &input.key, "value": &val_json }));

    run_db_write(&ctx, "account_set_preference", request_id, &digest, None, || async {
        match settings::set_preference(&ctx.user, &input.key, val_json.as_ref())
            .await
            .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        {
            Ok(()) => Ok(ack_json(request_id)),
            Err(code) => Err(ToolError::validation(&ctx.trace_id, "value", code)),
        }
    })
    .await
}

async fn handle_sessions_list(ctx: McpRequestContext, args: Map<String, Value>) -> ToolResult<Value> {
    let input: PageArgs = decode_strict(args, &ctx.trace_id)?;
    let limit = parse_limit(&ctx.trace_id, input.limit)?;
    let items: Vec<Value> = account::session_activities(&ctx.user)
        .await
        .map_err(|_| ToolError::unavailable(&ctx.trace_id))?
        .into_iter()
        .map(|at| json!({ "last_activity": at }))
        .collect();

    let (page, next_cursor) = paginate_slice(
        &ctx,
        "account_sessions_list",
        None,
        None,
        &json!({}),
        items,
        (input.cursor.as_deref(), limit),
    )?;

    Ok(json!({ "items": page, "next_cursor": next_cursor }))
}

fn account_get_out() -> rmcp::model::JsonObject {
    let pref = nested_object(
        vec![
            ("key", enum_s(&["user.locale", "user.theme", "user.numerals"])),
            ("value", nullable(str_s(None, None))),
        ],
        &["key", "value"],
    );
    object_schema(
        vec![
            ("id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", str_s(None, None)),
            ("person", nullable(choice_s())),
            ("preferences", array_s(pref, None, None)),
        ],
        &["id", "revision", "name", "person", "preferences"],
    )
}

fn rename_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("revision", int_s(Some(1), None)),
            ("name", str_s(Some(1), Some(200))),
        ],
        &["request_id", "revision", "name"],
    )
}

fn pref_in() -> rmcp::model::JsonObject {
    object_schema(
        vec![
            ("request_id", uuid_s()),
            ("key", enum_s(&["user.locale", "user.theme", "user.numerals"])),
            ("value", nullable(str_s(Some(1), Some(32)))),
        ],
        &["request_id", "key"],
    )
}

fn sessions_out() -> rmcp::model::JsonObject {
    page_of_schema(nested_object(vec![("last_activity", time_s())], &["last_activity"]))
}
