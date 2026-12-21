use std::time::Instant;

use axum::body::Body;
use http::{HeaderValue, StatusCode, header};
use laravel::http::{Request, Response};
use laravel::prelude::*;
use laravel::str;
use serde_json::Value;
use tower::ServiceExt;

use crate::actions::oauth::McpPrincipal;
use crate::config::mcp::{Mcp, ValidatedMcpConfig};
use crate::mcp::McpRequestContext;
use crate::mcp::registry::find_tool;
use crate::mcp::transport::streamable_service;
use crate::models::User;
use crate::services::mcp_auth::{insufficient_scope_response, unauthorized_error};
use crate::support::locale::Locale;

/// Stateless Streamable HTTP MCP endpoint (`POST /mcp`).
pub async fn handle_post(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let started = Instant::now();
    let trace_id = str::uuid7().to_string();

    let Some(cfg) = request.extension::<ValidatedMcpConfig>().cloned() else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let Some(principal) = request.extension::<McpPrincipal>().cloned() else {
        return Err(unauthorized_error(&cfg, None));
    };

    if !is_json_content_type(request.header("content-type")) {
        return Ok((
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            [(header::CACHE_CONTROL, "no-store")],
            "Content-Type must be application/json",
        )
            .into_response());
    }

    if !accepts_mcp_media(request.header("accept")) {
        return Ok((
            StatusCode::NOT_ACCEPTABLE,
            [(header::CACHE_CONTROL, "no-store")],
            "Accept header must allow application/json or text/event-stream",
        )
            .into_response());
    }

    let raw_body = request.content().cloned().unwrap_or_default();
    let mcp_cfg = Mcp::current();
    if raw_body.len() > mcp_cfg.max_request_bytes {
        return Ok((
            StatusCode::PAYLOAD_TOO_LARGE,
            [(header::CACHE_CONTROL, "no-store")],
            "Request body exceeds maximum allowed size",
        )
            .into_response());
    }

    // Pre-dispatch OAuth scope check (§4 & §7): inspect the JSON-RPC envelope before SDK dispatch
    // or response framing and return real HTTP 403 `insufficient_scope` for out-of-scope calls.
    let mut rpc_method: Option<String> = None;
    let mut rpc_tool: Option<String> = None;
    if let Ok(Value::Object(envelope)) = serde_json::from_slice::<Value>(&raw_body)
        && let Some(method) = envelope.get("method").and_then(Value::as_str)
    {
        rpc_method = Some(method.to_owned());
        if method == "tools/call"
            && let Some(tool_name) = envelope
                .get("params")
                .and_then(Value::as_object)
                .and_then(|p| p.get("name"))
                .and_then(Value::as_str)
        {
            rpc_tool = Some(tool_name.to_owned());
            if let Some(spec) = find_tool(tool_name)
                && spec.is_enabled_in_deployment(&cfg)
                && !principal.has_all_scopes(spec.required_scopes())
            {
                tracing::info!(
                    trace_id = %trace_id,
                    user_id = %user.id,
                    grant_id = %principal.grant_id,
                    client_id = %principal.client_id,
                    tool = %tool_name,
                    status = 403,
                    duration_ms = started.elapsed().as_millis() as u64,
                    "mcp request rejected: insufficient_scope",
                );
                return Ok(insufficient_scope_response(&cfg, spec.required_scopes()));
            }
        }
    }

    let locale = Locale::of(&request);
    let ctx = McpRequestContext {
        user: user.clone(),
        principal: principal.clone(),
        config: cfg,
        locale,
        trace_id: trace_id.clone(),
        legacy_text_only: false,
    };

    // Rebuild the http::Request from raw bytes (untouched by TrimStrings) and attach per-request context.
    let mut http_req = request.into_http();
    *http_req.body_mut() = Body::from(raw_body);
    http_req.extensions_mut().insert(ctx);
    // rmcp dispatches on its own Tokio tasks, outside Laravel's task-local scope.
    let scope = laravel::context::Context::current().ok_or_else(|| laravel::Error::msg("Missing request context"))?;
    http_req.extensions_mut().insert(scope);

    let Ok(sdk_response) = streamable_service().clone().oneshot(http_req).await;
    let status_code = sdk_response.status().as_u16();
    let mut response = Response::from_http(sdk_response.map(Body::new));
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    tracing::info!(
        trace_id = %trace_id,
        user_id = %user.id,
        grant_id = %principal.grant_id,
        client_id = %principal.client_id,
        method = rpc_method.as_deref().unwrap_or("unknown"),
        tool = rpc_tool.as_deref().unwrap_or(""),
        status = status_code,
        duration_ms = started.elapsed().as_millis() as u64,
        "mcp request handled",
    );

    Ok(response)
}

/// Stateless `/mcp` does not serve GET or DELETE streams; authenticated callers receive 405 `Allow: POST`
/// (unauthenticated callers are stopped with 401 + WWW-Authenticate by `McpBearer` first).
pub async fn method_not_allowed(_user: Authenticated<User>) -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        [(header::ALLOW, "POST"), (header::CACHE_CONTROL, "no-store")],
        "",
    )
        .into_response()
}

fn is_json_content_type(value: Option<&str>) -> bool {
    value
        .and_then(|v| v.split(';').next())
        .map(str::trim)
        .is_some_and(|essence| essence.eq_ignore_ascii_case("application/json"))
}

fn accepts_mcp_media(value: Option<&str>) -> bool {
    let Some(raw) = value else {
        return true;
    };
    raw.split(',').any(|entry| {
        let essence = entry.split(';').next().map(str::trim).unwrap_or("");
        essence.eq_ignore_ascii_case("application/json")
            || essence.eq_ignore_ascii_case("text/event-stream")
            || essence == "*/*"
            || essence.eq_ignore_ascii_case("application/*")
    })
}
