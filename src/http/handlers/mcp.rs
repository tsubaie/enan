use axum::body::Body;
use laravel::prelude::*;

use crate::mcp;
use crate::models::User;

/// MCP-B02: one stateless MCP message in, one JSON answer out.
pub async fn store(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let mut message = request.into_http();
    let scope = laravel::context::Context::current().ok_or_else(|| laravel::Error::msg("No request context"))?;

    message.extensions_mut().insert(user);
    // The MCP library answers on a task of its own, where the request's context has to be taken along.
    message.extensions_mut().insert(scope);

    Ok(Response::from_http(mcp::service().handle(message).await.map(Body::new)))
}
