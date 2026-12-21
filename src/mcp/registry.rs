use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, LazyLock};

use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use serde_json::{Map, Value};

use crate::config::mcp::{
    McpDomain, SCOPE_ACCOUNT, SCOPE_ADMIN_READ, SCOPE_ADMIN_WRITE, SCOPE_DELETE, SCOPE_READ, SCOPE_WRITE,
    ValidatedMcpConfig,
};
use crate::mcp::McpRequestContext;
use crate::mcp::errors::ToolResult;
use crate::models::User;

pub type BoxToolFuture<'a> = Pin<Box<dyn Future<Output = ToolResult<Value>> + Send + 'a>>;
pub type ToolHandlerFn = fn(McpRequestContext, Map<String, Value>) -> BoxToolFuture<'static>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolScopeTier {
    /// Baseline read: `enan.read`.
    R,
    /// Workspace write: `enan.read` + `enan.write`.
    W,
    /// Workspace delete: `enan.read` + `enan.write` + `enan.delete`.
    D,
    /// Personal account settings/sessions: `enan.read` + `enan.account`.
    P,
    /// Admin read: `enan.read` + `enan.admin.read`.
    A,
    /// Admin write: `enan.read` + `enan.admin.read` + `enan.admin.write`.
    M,
    /// Destructive admin write: both `M` and `D` sets.
    MPlusD,
}

impl ToolScopeTier {
    pub fn required_scopes(self) -> &'static [&'static str] {
        match self {
            Self::R => &[SCOPE_READ],
            Self::W => &[SCOPE_READ, SCOPE_WRITE],
            Self::D => &[SCOPE_READ, SCOPE_WRITE, SCOPE_DELETE],
            Self::P => &[SCOPE_READ, SCOPE_ACCOUNT],
            Self::A => &[SCOPE_READ, SCOPE_ADMIN_READ],
            Self::M => &[SCOPE_READ, SCOPE_ADMIN_READ, SCOPE_ADMIN_WRITE],
            Self::MPlusD => &[
                SCOPE_READ,
                SCOPE_WRITE,
                SCOPE_DELETE,
                SCOPE_ADMIN_READ,
                SCOPE_ADMIN_WRITE,
            ],
        }
    }
}

pub struct ToolSpec {
    pub name: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub domain: McpDomain,
    pub extra_domains: &'static [McpDomain],
    pub tier: ToolScopeTier,
    pub read_only: bool,
    pub destructive: bool,
    pub idempotent: bool,
    pub open_world: bool,
    pub admin_only: bool,
    pub input_schema: fn() -> JsonObject,
    pub output_schema: fn() -> JsonObject,
    pub handler: ToolHandlerFn,
}

impl ToolSpec {
    pub fn required_scopes(&self) -> &'static [&'static str] {
        self.tier.required_scopes()
    }

    pub fn is_enabled_in_deployment(&self, cfg: &ValidatedMcpConfig) -> bool {
        if !self.read_only && cfg.read_only {
            return false;
        }
        if !cfg.enabled_domains.contains(&self.domain) {
            return false;
        }
        if !self.extra_domains.iter().all(|d| cfg.enabled_domains.contains(d)) {
            return false;
        }
        self.required_scopes()
            .iter()
            .all(|s| cfg.enabled_resource_scopes.iter().any(|enabled| enabled == s))
    }

    pub fn is_visible_to(&self, ctx: &McpRequestContext) -> bool {
        if !self.is_enabled_in_deployment(&ctx.config) {
            return false;
        }
        if !ctx.allows_domain(self.domain) {
            return false;
        }
        if !self.extra_domains.iter().all(|d| ctx.allows_domain(*d)) {
            return false;
        }
        if !ctx.principal.has_all_scopes(self.required_scopes()) {
            return false;
        }
        if self.admin_only && !ctx.user.is_admin() {
            return false;
        }
        true
    }

    pub fn to_rmcp_tool(&self) -> Tool {
        let annotations = ToolAnnotations::with_title(self.title)
            .read_only(self.read_only)
            .destructive(self.destructive)
            .idempotent(self.idempotent)
            .open_world(self.open_world);

        Tool::new(self.name, self.description, Arc::new((self.input_schema)()))
            .with_title(self.title)
            .with_raw_output_schema(Arc::new((self.output_schema)()))
            .with_annotations(annotations)
    }
}

static CATALOG: LazyLock<Vec<ToolSpec>> = LazyLock::new(crate::mcp::tools::all_tools);

pub fn all_tools() -> &'static [ToolSpec] {
    &CATALOG
}

pub fn find_tool(name: &str) -> Option<&'static ToolSpec> {
    CATALOG.iter().find(|spec| spec.name == name)
}

pub fn visible_tools(ctx: &McpRequestContext) -> Vec<&'static ToolSpec> {
    CATALOG.iter().filter(|spec| spec.is_visible_to(ctx)).collect()
}

pub fn is_global_admin(user: &User) -> bool {
    user.is_admin()
}
