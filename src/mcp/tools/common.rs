use std::collections::HashSet;

use laravel::numeric::Decimal;
use laravel::str::Uuid;
use laravel::validation::Sometimes;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::mcp::errors::{ToolError, ToolResult};

pub const MAX_TITLE_CHARS: usize = 500;
pub const MAX_TEXT_CHARS: usize = 50_000;
pub const MAX_DECIMAL_ABS: &str = "9999999999";

/// Stage 1 of two-stage dispatch: extract a routing UUID before decoding or validating any other fields.
pub fn extract_routing_uuid(args: &Map<String, Value>, field: &str, trace_id: &str) -> ToolResult<Uuid> {
    let raw = args
        .get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| ToolError::validation(trace_id, field, "required"))?;
    raw.parse::<Uuid>()
        .map_err(|_| ToolError::validation(trace_id, field, "invalid_uuid"))
}

pub fn extract_optional_routing_uuid(
    args: &Map<String, Value>,
    field: &str,
    trace_id: &str,
) -> ToolResult<Option<Uuid>> {
    match args.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(raw)) => raw
            .parse::<Uuid>()
            .map(Some)
            .map_err(|_| ToolError::validation(trace_id, field, "invalid_uuid")),
        Some(_) => Err(ToolError::validation(trace_id, field, "invalid_uuid")),
    }
}

/// Stage 2 of two-stage dispatch: strictly decode the closed input struct (`#[serde(deny_unknown_fields)]`).
pub fn decode_strict<T: DeserializeOwned>(args: Map<String, Value>, trace_id: &str) -> ToolResult<T> {
    serde_json::from_value(Value::Object(args)).map_err(|err| {
        let msg = err.to_string();
        if msg.contains("unknown field") {
            ToolError::validation(trace_id, "arguments", "unknown_field")
        } else {
            ToolError::validation(trace_id, "arguments", "invalid_input")
        }
    })
}

/// Validates a fresh non-nil UUIDv4 `request_id` (required on every mutation).
pub fn parse_request_id(raw: &str, trace_id: &str) -> ToolResult<Uuid> {
    let id = raw
        .parse::<Uuid>()
        .map_err(|_| ToolError::validation(trace_id, "request_id", "invalid_uuid"))?;
    // Require the hyphenated form in the tool schema and RFC 9562 variant bits (10xx).
    if raw.len() != 36 || id.get_version_num() != 4 || id.as_bytes()[8] >> 6 != 0b10 {
        return Err(ToolError::validation(trace_id, "request_id", "invalid_uuid"));
    }
    Ok(id)
}

/// Normalizes a required nonblank title (trims whitespace, enforces 1..=500 chars).
pub fn normalize_title(raw: &str, field: &str, trace_id: &str) -> ToolResult<String> {
    let trimmed = raw.trim();
    let count = trimmed.chars().count();
    if count == 0 {
        return Err(ToolError::validation(trace_id, field, "required"));
    }
    if count > MAX_TITLE_CHARS {
        return Err(ToolError::validation(trace_id, field, "max_length"));
    }
    Ok(trimmed.to_owned())
}

/// Normalizes an optional trimmed string, converting blank strings to `None` and checking max chars.
pub fn normalize_opt_string(
    raw: Option<String>,
    field: &str,
    max_chars: usize,
    trace_id: &str,
) -> ToolResult<Option<String>> {
    match raw {
        None => Ok(None),
        Some(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            if trimmed.chars().count() > max_chars {
                return Err(ToolError::validation(trace_id, field, "max_length"));
            }
            Ok(Some(trimmed.to_owned()))
        }
    }
}

/// Normalizes a Markdown text field WITHOUT trimming trailing list-marker whitespace (NOTES-B23).
pub fn validate_markdown_opt(raw: Option<String>, field: &str, trace_id: &str) -> ToolResult<Option<String>> {
    match raw {
        None => Ok(None),
        Some(value) => {
            if value.chars().count() > MAX_TEXT_CHARS {
                return Err(ToolError::validation(trace_id, field, "max_length"));
            }
            Ok(Some(value))
        }
    }
}

/// Validates a `Sometimes<Option<String>>` trimmed field inside a `Patch<X>`.
pub fn normalize_patch_opt_string(
    input: Sometimes<Option<String>>,
    field: &str,
    max_chars: usize,
    trace_id: &str,
) -> ToolResult<Sometimes<Option<String>>> {
    match input {
        Sometimes::Present(val) => Ok(Sometimes::Present(normalize_opt_string(
            val, field, max_chars, trace_id,
        )?)),
        _ => Ok(Sometimes::default()),
    }
}

/// Validates a `Sometimes<String>` required nonblank field inside a `Patch<X>`.
pub fn normalize_patch_title(input: Sometimes<String>, field: &str, trace_id: &str) -> ToolResult<Sometimes<String>> {
    match input {
        Sometimes::Present(val) => Ok(Sometimes::Present(normalize_title(&val, field, trace_id)?)),
        _ => Ok(Sometimes::default()),
    }
}

/// Validates a list of distinct UUIDs within `min..=max`.
pub fn validate_ids(ids: &[Uuid], min: usize, max: usize, trace_id: &str) -> ToolResult<()> {
    if ids.len() < min || ids.len() > max {
        return Err(ToolError::validation(trace_id, "ids", "out_of_range"));
    }
    let unique: HashSet<Uuid> = ids.iter().copied().collect();
    if unique.len() != ids.len() {
        return Err(ToolError::validation(trace_id, "ids", "duplicate_ids"));
    }
    Ok(())
}

/// Parses a finite decimal string within −9,999,999,999..=9,999,999,999.
pub fn parse_bounded_decimal(raw: &str, field: &str, trace_id: &str) -> ToolResult<Decimal> {
    let trimmed = raw.trim();
    let dec: Decimal = trimmed
        .parse()
        .map_err(|_| ToolError::validation(trace_id, field, "invalid_decimal"))?;
    let max: Decimal = MAX_DECIMAL_ABS.parse().expect("valid constant");
    let min: Decimal = format!("-{MAX_DECIMAL_ABS}").parse().expect("valid constant");
    if dec < min || dec > max {
        return Err(ToolError::validation(trace_id, field, "out_of_range"));
    }
    Ok(dec)
}

/// Validates tag list items (nonblank, ≤50 chars each, count ≤ max_items).
pub fn validate_tags(tags: &[String], max_items: usize, trace_id: &str) -> ToolResult<Vec<String>> {
    if tags.len() > max_items {
        return Err(ToolError::validation(trace_id, "tags", "max_items"));
    }
    let mut out = Vec::with_capacity(tags.len());
    for tag in tags {
        let trimmed = tag.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 50 {
            return Err(ToolError::validation(trace_id, "tags", "invalid_tag"));
        }
        out.push(trimmed.to_owned());
    }
    Ok(out)
}

/// Validates that `changes` object has at least 1 supplied field.
pub fn ensure_nonempty_patch(args: &Map<String, Value>, trace_id: &str) -> ToolResult<()> {
    let Some(Value::Object(changes)) = args.get("changes") else {
        return Err(ToolError::validation(trace_id, "changes", "required"));
    };
    if changes.is_empty() {
        return Err(ToolError::validation(trace_id, "changes", "min_properties"));
    }
    Ok(())
}

/// Rejects cursor on a detail tool when `section` is omitted (§6: "A cursor requires `section`").
pub fn check_detail_cursor(cursor: Option<&str>, section: Option<&str>, trace_id: &str) -> ToolResult<()> {
    if cursor.is_some() && section.is_none() {
        return Err(ToolError::validation(trace_id, "section", "required_with_cursor"));
    }
    Ok(())
}

pub fn ack_json(request_id: Uuid) -> Value {
    json!({ "request_id": request_id, "ok": true })
}

pub fn saved_json(request_id: Uuid, id: Uuid, revision: i64) -> Value {
    json!({ "request_id": request_id, "ok": true, "id": id, "revision": revision })
}

pub fn removed_json(request_id: Uuid, id: Uuid, revision: i64, op: Uuid) -> Value {
    json!({ "request_id": request_id, "ok": true, "id": id, "revision": revision, "op": op })
}

pub fn counted_json(request_id: Uuid, affected: u64) -> Value {
    json!({ "request_id": request_id, "ok": true, "affected": affected })
}

pub fn batch_json(request_id: Uuid, affected: u64, op: Uuid) -> Value {
    json!({ "request_id": request_id, "ok": true, "affected": affected, "op": op })
}

pub fn queued_json(request_id: Uuid) -> Value {
    json!({ "request_id": request_id, "ok": true, "accepted": true })
}
