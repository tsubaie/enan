use laravel::http::{Response, StatusCode, header};
use laravel::prelude::*;
use serde_json::Value;

use crate::actions::oauth::{self, AuthCodeExchangeInput, OAuthError, RefreshExchangeInput};
use crate::config::mcp::Mcp;
use crate::http::handlers::oauth_clients::oauth_error_response;

const MAX_TOKEN_BODY_BYTES: usize = 16 * 1024;

/// OAuth 2.1 token endpoint (`POST /oauth/token`). Accepts `application/x-www-form-urlencoded`
/// (and JSON fallback) from raw request bytes so OAuth secrets are never trimmed or altered.
pub async fn store(request: Request) -> laravel::Result<Response> {
    let Ok(cfg) = Mcp::current().validated() else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };

    let content_type = request
        .header("content-type")
        .and_then(|v| v.split(';').next())
        .map(str::trim)
        .unwrap_or("");

    let raw = request.content().map(|b| b.as_ref()).unwrap_or_default();
    if raw.len() > MAX_TOKEN_BODY_BYTES {
        return Ok(StatusCode::PAYLOAD_TOO_LARGE.into_response());
    }

    let params = if content_type.eq_ignore_ascii_case("application/x-www-form-urlencoded") {
        parse_form_params(raw)
    } else if content_type.eq_ignore_ascii_case("application/json") {
        match parse_json_params(raw) {
            Some(p) => p,
            None => {
                return Ok(oauth_error_response(&OAuthError::invalid_request(
                    "Malformed JSON token request.",
                )));
            }
        }
    } else {
        return Ok(StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response());
    };

    let grant_type = params.first("grant_type").unwrap_or("");
    let result = match grant_type {
        "authorization_code" => {
            oauth::exchange_authorization_code(
                &cfg,
                AuthCodeExchangeInput {
                    client_id: params.first("client_id").unwrap_or("").to_owned(),
                    code: params.first("code").unwrap_or("").to_owned(),
                    redirect_uri: params.first("redirect_uri").unwrap_or("").to_owned(),
                    code_verifier: params.first("code_verifier").unwrap_or("").to_owned(),
                    resources: params.all("resource"),
                },
            )
            .await?
        }
        "refresh_token" => {
            oauth::exchange_refresh_token(
                &cfg,
                RefreshExchangeInput {
                    client_id: params.first("client_id").unwrap_or("").to_owned(),
                    refresh_token: params.first("refresh_token").unwrap_or("").to_owned(),
                    scope: params.first("scope").map(str::to_owned),
                    resources: params.all("resource"),
                },
            )
            .await?
        }
        "" => Err(OAuthError::invalid_request("grant_type is required.")),
        _ => Err(OAuthError::unsupported_grant_type(
            "Only authorization_code and refresh_token grant types are supported.",
        )),
    };

    match result {
        Ok(tokens) => Ok((
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/json"),
                (header::CACHE_CONTROL, "no-store"),
                (header::PRAGMA, "no-cache"),
            ],
            serde_json::to_string(&tokens)?,
        )
            .into_response()),
        Err(err) => Ok(oauth_error_response(&err)),
    }
}

pub struct RawParams(Vec<(String, String)>);

impl RawParams {
    pub fn first(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn all(&self, name: &str) -> Vec<String> {
        self.0
            .iter()
            .filter(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
            .collect()
    }
}

pub fn parse_form_params(raw: &[u8]) -> RawParams {
    let pairs = form_urlencoded::parse(raw)
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    RawParams(pairs)
}

fn parse_json_params(raw: &[u8]) -> Option<RawParams> {
    let Value::Object(map) = serde_json::from_slice::<Value>(raw).ok()? else {
        return None;
    };
    let mut pairs = Vec::new();
    for (key, value) in map {
        match value {
            Value::String(s) => pairs.push((key, s)),
            Value::Array(items) => {
                for item in items {
                    if let Value::String(s) = item {
                        pairs.push((key.clone(), s));
                    }
                }
            }
            _ => {}
        }
    }
    Some(RawParams(pairs))
}
