use laravel::http::StatusCode;
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions::oauth;

#[laravel::input]
pub struct Revocation {
    client_id: Option<Uuid>,
    token: Option<String>,
}

/// MCP-B08: the app disconnects itself. The answer never says whether the token was known (RFC 7009).
pub async fn store(request: Request) -> laravel::Result<StatusCode> {
    if let Ok(Revocation {
        client_id: Some(client_id),
        token: Some(token),
    }) = request.parse()
    {
        oauth::revoke_token(client_id, &token).await?;
    }

    Ok(StatusCode::OK)
}
