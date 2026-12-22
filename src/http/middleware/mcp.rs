use laravel::http::{Next, Request, Response, middleware};

use crate::config::mcp;

/// MCP-B01: while the connector is off, none of its addresses exist.
#[middleware]
pub async fn ensure_mcp_enabled(request: Request, next: Next) -> laravel::Result<Response> {
    if !mcp::enabled() {
        return Err(laravel::abort(404));
    }

    Ok(next.run(request).await)
}
