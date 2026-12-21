pub mod approvals;
pub mod cursors;
pub mod errors;
pub mod receipts;
pub mod registry;
pub mod schema;
pub mod tools;
pub mod transport;

use crate::actions::oauth::McpPrincipal;
use crate::config::mcp::{McpDomain, ValidatedMcpConfig};
use crate::models::{User, ViewerScope};
use crate::support::locale::Locale;

/// Per-request context extracted from `http::request::Parts` extensions inside `EnanMcpServer`.
#[derive(Clone, Debug)]
pub struct McpRequestContext {
    pub user: User,
    pub principal: McpPrincipal,
    pub config: ValidatedMcpConfig,
    pub locale: Locale,
    pub trace_id: String,
    pub legacy_text_only: bool,
}

impl McpRequestContext {
    pub async fn viewer_scope(&self) -> laravel::Result<Option<ViewerScope>> {
        self.user.viewer_scope().await
    }

    pub fn allows_domain(&self, domain: McpDomain) -> bool {
        self.principal.allows_domain(&self.config, domain)
    }

    pub fn is_read_only(&self) -> bool {
        self.config.read_only
    }
}
