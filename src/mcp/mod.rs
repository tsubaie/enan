//! The Claude connector (docs/features/mcp.md): an MCP server over the records a member can already see.

mod bearer;
mod server;
mod tools;

pub use bearer::Bearer;
pub use server::McpServer;
