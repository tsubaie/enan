use laravel::http::{Response, StatusCode, header};
use laravel::prelude::*;

use crate::actions::oauth;
use crate::config::mcp::Mcp;
use crate::http::handlers::oauth_tokens::parse_form_params;

const MAX_REVOKE_BODY_BYTES: usize = 8 * 1024;

/// RFC 7009 token revocation endpoint (`POST /oauth/revoke`). Always responds 200 OK without
/// disclosing whether the submitted token existed.
pub async fn store(request: Request) -> laravel::Result<Response> {
    if Mcp::current().validated().is_err() {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }

    let content_type = request
        .header("content-type")
        .and_then(|v| v.split(';').next())
        .map(str::trim)
        .unwrap_or("");
    if !content_type.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
        return Ok(StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response());
    }

    let raw = request.content().map(|b| b.as_ref()).unwrap_or_default();
    if raw.len() > MAX_REVOKE_BODY_BYTES {
        return Ok(StatusCode::PAYLOAD_TOO_LARGE.into_response());
    }

    let params = parse_form_params(raw);
    if let (Some(client_id), Some(token)) = (params.first("client_id"), params.first("token")) {
        oauth::revoke_token(client_id, token).await?;
    }

    Ok((
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store"), (header::PRAGMA, "no-cache")],
        "",
    )
        .into_response())
}
