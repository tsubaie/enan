use laravel::http::{Response, StatusCode, header};
use laravel::prelude::*;

use crate::actions::oauth::{self, ClientRegistrationInput, OAuthError};
use crate::config::mcp::Mcp;

const MAX_DCR_BODY_BYTES: usize = 16 * 1024;

/// RFC 7591 dynamic client registration endpoint (`POST /oauth/register`).
pub async fn store(request: Request) -> laravel::Result<Response> {
    let Ok(cfg) = Mcp::current().validated() else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    if !is_json_content_type(request.header("content-type")) {
        return Ok(StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response());
    }

    let raw = request.content().map(|b| b.as_ref()).unwrap_or_default();
    if raw.len() > MAX_DCR_BODY_BYTES {
        return Ok(StatusCode::PAYLOAD_TOO_LARGE.into_response());
    }

    let input: ClientRegistrationInput = match serde_json::from_slice(raw) {
        Ok(input) => input,
        Err(_) => {
            return Ok(oauth_error_response(&OAuthError::invalid_client_metadata(
                "Malformed JSON registration request.",
            )));
        }
    };

    match oauth::register_client(&cfg, input).await? {
        Ok(client) => Ok((
            StatusCode::CREATED,
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store"),
                (header::PRAGMA, "no-cache"),
            ],
            serde_json::to_string(&client)?,
        )
            .into_response()),
        Err(err) => Ok(oauth_error_response(&err)),
    }
}

fn is_json_content_type(value: Option<&str>) -> bool {
    value
        .and_then(|v| v.split(';').next())
        .map(str::trim)
        .is_some_and(|essence| essence.eq_ignore_ascii_case("application/json"))
}

pub fn oauth_error_response(error: &OAuthError) -> Response {
    let status = StatusCode::from_u16(error.status).unwrap_or(StatusCode::BAD_REQUEST);
    let body = serde_json::to_string(error)
        .unwrap_or_else(|_| r#"{"error":"invalid_request","error_description":"Request failed."}"#.to_owned());

    (
        status,
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
            (header::PRAGMA, "no-cache"),
        ],
        body,
    )
        .into_response()
}
