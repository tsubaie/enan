use laravel::http::{StatusCode, header};
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions::oauth::{self, OAuthError};
use crate::config::mcp;

#[laravel::input]
pub struct TokenRequest {
    grant_type: Option<String>,
    client_id: Option<Uuid>,
    code: Option<String>,
    redirect_uri: Option<String>,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
    resource: Option<String>,
}

const INCOMPLETE: OAuthError = OAuthError::new("invalid_request", "A required parameter is missing or malformed.");

/// MCP-B07: the token endpoint. Errors are the ones OAuth names, so they are not the app's own 422.
pub async fn store(request: Request) -> laravel::Result<Response> {
    let result = match request.parse::<TokenRequest>() {
        Ok(input) => exchange(input).await?,
        Err(_) => Err(INCOMPLETE),
    };

    Ok(match result {
        Ok(tokens) => ([(header::CACHE_CONTROL, "no-store")], Json(tokens)).into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, Json(error)).into_response(),
    })
}

async fn exchange(input: TokenRequest) -> laravel::Result<Result<oauth::Tokens, OAuthError>> {
    if input.resource.is_some_and(|resource| resource != mcp::resource()) {
        return Ok(Err(OAuthError::new("invalid_target", "Unknown resource.")));
    }
    let Some(client_id) = input.client_id else {
        return Ok(Err(INCOMPLETE));
    };

    match input.grant_type.as_deref() {
        Some("authorization_code") => {
            let (Some(code), Some(redirect_uri), Some(verifier)) =
                (input.code, input.redirect_uri, input.code_verifier)
            else {
                return Ok(Err(INCOMPLETE));
            };

            oauth::exchange_code(client_id, &code, &redirect_uri, &verifier).await
        }
        Some("refresh_token") => match input.refresh_token {
            Some(token) => oauth::refresh(client_id, &token).await,
            None => Ok(Err(INCOMPLETE)),
        },
        _ => Ok(Err(OAuthError::new(
            "unsupported_grant_type",
            "Use authorization_code or refresh_token.",
        ))),
    }
}
