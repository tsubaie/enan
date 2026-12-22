use laravel::prelude::*;

use crate::mcp::McpServer;
use crate::models::User;

/// MCP-B02: one stateless MCP message in, one JSON answer out.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    server: Inject<McpServer>,
    request: Request,
) -> laravel::Result<Response> {
    server.handle(user, request).await
}
