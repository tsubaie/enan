pub mod account;
pub mod admin;
pub mod comments;
pub mod committees;
pub mod common;
pub mod kpis;
pub mod notes;
pub mod notifications;
pub mod objectives;
pub mod people;
pub mod tasks;
pub mod workspace;

use crate::mcp::registry::ToolSpec;

/// Single source of truth for the entire 120-tool MCP catalog in deterministic order.
pub fn all_tools() -> Vec<ToolSpec> {
    let mut tools = Vec::with_capacity(120);
    tools.extend(workspace::specs());
    tools.extend(tasks::specs());
    tools.extend(notes::specs());
    tools.extend(committees::specs());
    tools.extend(kpis::specs());
    tools.extend(objectives::specs());
    tools.extend(people::specs());
    tools.extend(comments::specs());
    tools.extend(notifications::specs());
    tools.extend(account::specs());
    tools.extend(admin::specs());
    tools
}
