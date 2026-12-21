use laravel::crypt;
use laravel::str::Uuid;
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mcp::McpRequestContext;
use crate::mcp::errors::{ToolError, ToolResult};
use crate::mcp::receipts::canonical_json_digest;

const CURSOR_TTL_MINUTES: i64 = 60;

#[derive(Debug, Serialize, Deserialize)]
struct CursorPayload {
    user_id: Uuid,
    grant_id: Uuid,
    domains_hash: String,
    tool: String,
    parent_id: Option<Uuid>,
    section: Option<String>,
    filters_hash: String,
    offset: usize,
    expires_at: i64,
}

pub fn domains_digest(ctx: &McpRequestContext) -> String {
    let domains: Vec<&str> = ctx
        .principal
        .selected_domains
        .iter()
        .filter(|d| ctx.config.enabled_domains.contains(d))
        .map(|d| d.as_str())
        .collect();
    canonical_json_digest(&Value::from(domains))
}

pub fn encode_cursor(
    ctx: &McpRequestContext,
    tool: &str,
    parent_id: Option<Uuid>,
    section: Option<&str>,
    filters: &Value,
    offset: usize,
) -> laravel::Result<String> {
    let expires_at = (laravel::now().timestamp() + CURSOR_TTL_MINUTES.minutes()).as_second();
    let payload = CursorPayload {
        user_id: ctx.user.id,
        grant_id: ctx.principal.grant_id,
        domains_hash: domains_digest(ctx),
        tool: tool.to_owned(),
        parent_id,
        section: section.map(str::to_owned),
        filters_hash: canonical_json_digest(filters),
        offset,
        expires_at,
    };

    let raw = serde_json::to_string(&payload)?;
    crypt::encrypt_string(&raw)
}

pub fn decode_cursor(
    ctx: &McpRequestContext,
    tool: &str,
    parent_id: Option<Uuid>,
    section: Option<&str>,
    filters: &Value,
    cursor: &str,
) -> ToolResult<usize> {
    let raw =
        crypt::decrypt_string(cursor).map_err(|_| ToolError::validation(&ctx.trace_id, "cursor", "invalid_cursor"))?;
    let payload: CursorPayload =
        serde_json::from_str(&raw).map_err(|_| ToolError::validation(&ctx.trace_id, "cursor", "invalid_cursor"))?;

    let now = laravel::now().timestamp().as_second();
    if payload.expires_at <= now {
        return Err(ToolError::validation(&ctx.trace_id, "cursor", "cursor_expired"));
    }

    if payload.user_id != ctx.user.id
        || payload.grant_id != ctx.principal.grant_id
        || payload.domains_hash != domains_digest(ctx)
        || payload.tool != tool
        || payload.parent_id != parent_id
        || payload.section.as_deref() != section
        || payload.filters_hash != canonical_json_digest(filters)
    {
        return Err(ToolError::validation(&ctx.trace_id, "cursor", "cursor_mismatch"));
    }

    Ok(payload.offset)
}

/// Paginates an already-authorized slice into `{ items, next_cursor }`, encoding a signed cursor
/// bound to actor, grant, domains, tool, parent, section, and filters.
pub fn paginate_slice<T: Serialize>(
    ctx: &McpRequestContext,
    tool: &str,
    parent_id: Option<Uuid>,
    section: Option<&str>,
    filters: &Value,
    all_items: Vec<T>,
    (cursor, limit): (Option<&str>, usize),
) -> ToolResult<(Vec<T>, Option<String>)> {
    let offset = match cursor {
        Some(raw) => decode_cursor(ctx, tool, parent_id, section, filters, raw)?,
        None => 0,
    };

    let total = all_items.len();
    if offset >= total {
        return Ok((Vec::new(), None));
    }

    let page: Vec<T> = all_items.into_iter().skip(offset).take(limit).collect();
    let next_offset = offset + page.len();
    let next_cursor = if next_offset < total {
        Some(
            encode_cursor(ctx, tool, parent_id, section, filters, next_offset)
                .map_err(|_| ToolError::unavailable(&ctx.trace_id))?,
        )
    } else {
        None
    };

    Ok((page, next_cursor))
}

/// Standard page limit bounds: default 20, clamped/validated 1..=50.
pub fn parse_limit(trace_id: &str, limit: Option<i64>) -> ToolResult<usize> {
    match limit {
        None => Ok(20),
        Some(v) if (1..=50).contains(&v) => Ok(v as usize),
        Some(_) => Err(ToolError::validation(trace_id, "limit", "out_of_range")),
    }
}
