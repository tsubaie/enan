use laravel::http::StatusCode;
use laravel::prelude::*;
use serde_json::json;

use crate::actions::oauth::{self, OAuthError};

#[laravel::input]
pub struct Registration {
    client_name: Option<String>,
    redirect_uris: Vec<String>,
}

/// MCP-B04: dynamic client registration (RFC 7591). The answer says what every app gets, whatever it asked for.
pub async fn store(request: Request) -> laravel::Result<Response> {
    let Ok(input) = request.parse::<Registration>() else {
        let error = OAuthError::new("invalid_client_metadata", "redirect_uris is required.");

        return Ok((StatusCode::BAD_REQUEST, Json(error)).into_response());
    };

    Ok(
        match oauth::register(input.client_name.as_deref(), input.redirect_uris).await? {
            Ok(client) => (
                StatusCode::CREATED,
                Json(json!({
                    "client_id": client.id,
                    "client_id_issued_at": client.created_at.as_second(),
                    "client_name": client.name,
                    "redirect_uris": client.redirect_uris,
                    "grant_types": ["authorization_code", "refresh_token"],
                    "response_types": ["code"],
                    "token_endpoint_auth_method": "none",
                })),
            )
                .into_response(),
            Err(error) => (StatusCode::BAD_REQUEST, Json(error)).into_response(),
        },
    )
}
