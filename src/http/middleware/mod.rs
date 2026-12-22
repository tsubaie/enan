mod handle_inertia_requests;
mod mcp;
mod workspace;

pub use handle_inertia_requests::HandleInertiaRequests;
pub use mcp::ensure_mcp_enabled;
pub use workspace::{apply_workspace_settings, ensure_active};
