use laravel::http::{Next, Request, Response, middleware};

use crate::actions::oauth;

/// MCP-B01: while the connector is off, none of its addresses exist.
#[middleware]
pub async fn ensure_mcp_enabled(request: Request, next: Next) -> laravel::Result<Response> {
    if !oauth::enabled().await? {
        return Err(laravel::abort(404));
    }

    Ok(next.run(request).await)
}
