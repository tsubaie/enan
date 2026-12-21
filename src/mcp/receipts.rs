use std::collections::BTreeMap;
use std::future::Future;

use laravel::db;
use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::str::Uuid;
use laravel::time::ToSpan;
use serde_json::Value;

use crate::config::mcp::Mcp;
use crate::mcp::McpRequestContext;
use crate::mcp::approvals::{ApprovalSpec, consume_approved_in_tx, ensure_approved};
use crate::mcp::errors::{ToolError, ToolResult};
use crate::models::{McpReceiptState, McpWriteReceipt};
use crate::support::digest::sha256;

/// Produces a deterministic SHA-256 hex digest of a JSON value with recursively sorted keys,
/// preserving omissions vs explicit nulls and preserving array ordering.
pub fn canonical_json_digest(value: &Value) -> String {
    let canonical = canonicalize_value(value);
    let serialized = serde_json::to_string(&canonical).unwrap_or_default();
    sha256(serialized.as_bytes())
}

fn canonicalize_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, Value> = map.iter().map(|(k, v)| (k, canonicalize_value(v))).collect();
            let mut out = serde_json::Map::with_capacity(sorted.len());
            for (k, v) in sorted {
                out.insert(k.clone(), v);
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonicalize_value).collect()),
        other => other.clone(),
    }
}

/// Normalizes a decimal string so equivalent scales (`"92.75"` and `"92.7500"`) produce the exact
/// same canonical representation for idempotency digests.
pub fn normalize_decimal_str(raw: &str) -> Option<String> {
    let dec: Decimal = raw.trim().parse().ok()?;
    let text = dec.to_string();
    if let Some((whole, frac)) = text.split_once('.') {
        let trimmed_frac = frac.trim_end_matches('0');
        if trimmed_frac.is_empty() {
            Some(whole.to_owned())
        } else {
            Some(format!("{whole}.{trimmed_frac}"))
        }
    } else {
        Some(text)
    }
}

/// Checks for an existing receipt before running stale-version checks or side effects.
pub async fn check_existing_receipt(
    ctx: &McpRequestContext,
    tool: &str,
    request_id: Uuid,
    args_digest: &str,
) -> ToolResult<Option<Value>> {
    let now = laravel::now().timestamp();
    let existing = McpWriteReceipt::first_where(
        McpWriteReceipt::grant_id.eq(ctx.principal.grant_id)
            & McpWriteReceipt::tool.eq(tool)
            & McpWriteReceipt::request_id.eq(request_id),
    )
    .await
    .map_err(|_| ToolError::unavailable(&ctx.trace_id))?;

    let Some(receipt) = existing else {
        return Ok(None);
    };

    if receipt.expires_at <= now {
        return Ok(None);
    }

    if receipt.args_digest != args_digest {
        return Err(ToolError::conflict(
            &ctx.trace_id,
            "This request_id was already used with different arguments.",
        ));
    }

    match receipt.state {
        McpReceiptState::Committed => Ok(receipt.outcome),
        McpReceiptState::InFlight | McpReceiptState::OutcomeUnknown => Err(ToolError::outcome_unknown(&ctx.trace_id)),
    }
}

/// Executes a database-backed write tool atomically inside one outer transaction:
/// 1. Checks & locks receipt (replaying committed receipts before stale-version checks).
/// 2. If `approval` is provided, requires & atomically consumes the approved browser review.
/// 3. Runs `action` (inner `db::transaction` nests via savepoints; events defer to outer commit).
/// 4. Persists the committed receipt inside the same transaction; rolls back everything on `Err`.
pub async fn run_db_write<F, Fut>(
    ctx: &McpRequestContext,
    tool: &str,
    request_id: Uuid,
    args_digest: &str,
    approval: Option<ApprovalSpec>,
    action: F,
) -> ToolResult<Value>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ToolResult<Value>>,
{
    if let Some(replayed) = check_existing_receipt(ctx, tool, request_id, args_digest).await? {
        return Ok(replayed);
    }

    // If approval is needed and not yet granted, create/return the pending approval outside the write tx
    // so the approval row commits cleanly while returning `approval_required`.
    let approved_id = match approval {
        Some(spec) => Some(ensure_approved(ctx, tool, request_id, args_digest, spec).await?),
        None => None,
    };

    let grant_id = ctx.principal.grant_id;
    let trace_id = ctx.trace_id.clone();
    let now = laravel::now().timestamp();
    let expires_at = now + (Mcp::current().receipt_ttl_hours as i64).hours();

    let mut tx = db::begin().await.map_err(|_| ToolError::unavailable(&trace_id))?;

    let tx_outcome: Result<ToolResult<Value>, laravel::Error> = tx
        .scope(async |_| {
            // Re-check with row lock inside the transaction to serialize simultaneous identical retries.
            if let Some(existing) = McpWriteReceipt::query()
                .filter(
                    McpWriteReceipt::grant_id.eq(grant_id)
                        & McpWriteReceipt::tool.eq(tool)
                        & McpWriteReceipt::request_id.eq(request_id),
                )
                .lock_for_update()
                .first()
                .await?
            {
                if existing.args_digest != args_digest {
                    return Ok(Err(ToolError::conflict(
                        &trace_id,
                        "This request_id was already used with different arguments.",
                    )));
                }
                if existing.state == McpReceiptState::Committed
                    && let Some(outcome) = existing.outcome
                {
                    return Ok(Ok(outcome));
                }
                return Ok(Err(ToolError::outcome_unknown(&trace_id)));
            }

            if let Some((approval_id, ref expected_versions)) = approved_id
                && let Err(err) = consume_approved_in_tx(ctx, approval_id, expected_versions).await?
            {
                return Ok(Err(err));
            }

            match action().await {
                Ok(outcome) => {
                    create!(McpWriteReceipt {
                        grant_id: grant_id,
                        tool: tool,
                        request_id: request_id,
                        args_digest: args_digest,
                        state: McpReceiptState::Committed,
                        outcome: Some(outcome.clone()),
                        expires_at: expires_at,
                    })
                    .await?;
                    Ok(Ok(outcome))
                }
                Err(tool_err) => Ok(Err(tool_err)),
            }
        })
        .await;

    match tx_outcome {
        Ok(Ok(outcome)) => {
            tx.commit().await.map_err(|_| ToolError::unavailable(&trace_id))?;
            Ok(outcome)
        }
        Ok(Err(tool_err)) => {
            let _ = tx.rollback().await;
            Err(tool_err)
        }
        Err(db_err) if db::is_unique_violation(&db_err) => {
            let _ = tx.rollback().await;
            // Concurrent identical request won the race; replay its committed receipt or report conflict.
            if let Some(replayed) = check_existing_receipt(ctx, tool, request_id, args_digest).await? {
                Ok(replayed)
            } else {
                Err(ToolError::conflict(
                    &trace_id,
                    "Concurrent duplicate request in progress.",
                ))
            }
        }
        Err(_) => {
            let _ = tx.rollback().await;
            Err(ToolError::unavailable(&trace_id))
        }
    }
}

/// Outcome of a side-effectful external/queue/updater dispatch.
pub enum SideEffectOutcome {
    Committed(Value),
    RefusedBeforeDispatch(ToolError),
    Uncertain,
}

/// Executes a queue/filesystem/updater side-effect tool using durable `in_flight` reservation
/// before dispatch, preventing blind redispatch after a crash (§5.5).
pub async fn run_side_effect_write<F, Fut>(
    ctx: &McpRequestContext,
    tool: &str,
    request_id: Uuid,
    args_digest: &str,
    approval: Option<ApprovalSpec>,
    dispatch: F,
) -> ToolResult<Value>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = SideEffectOutcome>,
{
    if let Some(replayed) = check_existing_receipt(ctx, tool, request_id, args_digest).await? {
        return Ok(replayed);
    }

    let approved_id = match approval {
        Some(spec) => Some(ensure_approved(ctx, tool, request_id, args_digest, spec).await?),
        None => None,
    };

    let grant_id = ctx.principal.grant_id;
    let trace_id = ctx.trace_id.clone();
    let now = laravel::now().timestamp();
    let expires_at = now + (Mcp::current().receipt_ttl_hours as i64).hours();

    // Step 1: Durably reserve `in_flight` and consume approval BEFORE dispatching.
    let mut tx = db::begin().await.map_err(|_| ToolError::unavailable(&trace_id))?;
    let reserved: Result<ToolResult<Uuid>, laravel::Error> = tx
        .scope(async |_| {
            if let Some(existing) = McpWriteReceipt::query()
                .filter(
                    McpWriteReceipt::grant_id.eq(grant_id)
                        & McpWriteReceipt::tool.eq(tool)
                        & McpWriteReceipt::request_id.eq(request_id),
                )
                .lock_for_update()
                .first()
                .await?
            {
                if existing.args_digest != args_digest {
                    return Ok(Err(ToolError::conflict(
                        &trace_id,
                        "This request_id was already used with different arguments.",
                    )));
                }
                return Ok(Err(ToolError::outcome_unknown(&trace_id)));
            }

            if let Some((approval_id, ref expected_versions)) = approved_id
                && let Err(err) = consume_approved_in_tx(ctx, approval_id, expected_versions).await?
            {
                return Ok(Err(err));
            }

            let row = create!(McpWriteReceipt {
                grant_id: grant_id,
                tool: tool,
                request_id: request_id,
                args_digest: args_digest,
                state: McpReceiptState::InFlight,
                outcome: None::<Value>,
                expires_at: expires_at,
            })
            .await?;

            Ok(Ok(row.id))
        })
        .await;

    let receipt_id = match reserved {
        Ok(Ok(id)) => {
            tx.commit().await.map_err(|_| ToolError::unavailable(&trace_id))?;
            id
        }
        Ok(Err(err)) => {
            let _ = tx.rollback().await;
            return Err(err);
        }
        Err(_) => {
            let _ = tx.rollback().await;
            return Err(ToolError::unavailable(&trace_id));
        }
    };

    // Step 2: Run external/queue dispatch and record committed / clean refusal / outcome_unknown.
    match dispatch().await {
        SideEffectOutcome::Committed(outcome) => {
            let _ = McpWriteReceipt::query()
                .filter(McpWriteReceipt::id.eq(receipt_id))
                .update()
                .state(McpReceiptState::Committed)
                .outcome(Some(outcome.clone()))
                .await;
            Ok(outcome)
        }
        SideEffectOutcome::RefusedBeforeDispatch(err) => {
            let _ = McpWriteReceipt::query()
                .filter(McpWriteReceipt::id.eq(receipt_id))
                .delete()
                .await;
            Err(err)
        }
        SideEffectOutcome::Uncertain => {
            let _ = McpWriteReceipt::query()
                .filter(McpWriteReceipt::id.eq(receipt_id))
                .update()
                .state(McpReceiptState::OutcomeUnknown)
                .await;
            Err(ToolError::outcome_unknown(&trace_id))
        }
    }
}
