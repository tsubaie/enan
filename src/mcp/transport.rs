use std::borrow::Cow;
use std::sync::LazyLock;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, Implementation, InitializeRequestParams, InitializeResult,
    ListToolsResult, PaginatedRequestParams, ProtocolVersion, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler};
use serde_json::{Map, Value, json};

use crate::config::mcp::Mcp;
use crate::mcp::McpRequestContext;
use crate::mcp::cursors::paginate_slice;
use crate::mcp::errors::{ToolError, success_result};
use crate::mcp::registry::{find_tool, visible_tools};

const TOOLS_LIST_PAGE_SIZE: usize = 40;

#[derive(Clone, Default)]
pub struct EnanMcpServer;

impl EnanMcpServer {
    fn request_scope(context: &RequestContext<RoleServer>) -> Result<laravel::context::Context, McpError> {
        context
            .extensions
            .get::<http::request::Parts>()
            .and_then(|parts| parts.extensions.get::<laravel::context::Context>())
            .cloned()
            .ok_or_else(|| McpError::internal_error("missing request scope", None))
    }

    fn extract_context(context: &RequestContext<RoleServer>) -> Result<McpRequestContext, McpError> {
        let mut ctx = context
            .extensions
            .get::<http::request::Parts>()
            .and_then(|parts| parts.extensions.get::<McpRequestContext>())
            .cloned()
            .ok_or_else(|| McpError::internal_error("missing authenticated MCP context", None))?;

        let legacy_text_only = context
            .protocol_version()
            .is_some_and(|v| v.as_str() < ProtocolVersion::V_2025_06_18.as_str());
        ctx.legacy_text_only = legacy_text_only;
        Ok(ctx)
    }
}

impl ServerHandler for EnanMcpServer {
    fn get_info(&self) -> ServerConfig {
        let capabilities = ServerCapabilities::builder().enable_tools().build();
        let mut info = ServerConfig::new(capabilities)
            .with_server_info(Implementation::new("enan-mcp", env!("CARGO_PKG_VERSION")));
        info.protocol_version = ProtocolVersion::V_2025_11_25;
        info
    }

    fn supported_protocol_versions(&self) -> Cow<'static, [ProtocolVersion]> {
        Cow::Borrowed(ProtocolVersion::KNOWN_VERSIONS)
    }

    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, McpError> {
        // Verify authenticated context is present on every request, including initialize.
        let _ = Self::extract_context(&context)?;
        context.peer.set_peer_info(request.clone());
        self.negotiate_initialize(&request)
    }

    async fn list_tools(
        &self,
        request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let ctx = Self::extract_context(&context)?;
        Self::request_scope(&context)?
            .scope(async move {
                let tools: Vec<Tool> = visible_tools(&ctx)
                    .into_iter()
                    .map(|spec| spec.to_rmcp_tool())
                    .collect();
                let cursor = request.as_ref().and_then(|p| p.cursor.as_deref());
                let filters = json!({
                    "scopes": ctx.principal.scopes.iter().collect::<Vec<_>>(),
                    "read_only": ctx.config.read_only,
                    "is_admin": ctx.user.is_admin(),
                });

                let (page, next_cursor) = paginate_slice(
                    &ctx,
                    "tools/list",
                    None,
                    None,
                    &filters,
                    tools,
                    (cursor, TOOLS_LIST_PAGE_SIZE),
                )
                .map_err(|err| McpError::invalid_params(err.message, None))?;

                let mut result = ListToolsResult::with_all_items(page);
                result.next_cursor = next_cursor;
                Ok(result)
            })
            .await
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        let ctx = Self::extract_context(&context)?;
        let tool_name = request.name.as_ref();

        let Some(spec) = find_tool(tool_name) else {
            return Err(McpError::invalid_params(format!("Unknown tool: {tool_name}"), None));
        };

        // Deployment / domain / read-only / global policy checks.
        if !spec.is_enabled_in_deployment(&ctx.config) {
            return Err(McpError::invalid_params(
                format!("Tool is not enabled: {tool_name}"),
                None,
            ));
        }

        if !ctx.allows_domain(spec.domain) || !spec.extra_domains.iter().all(|d| ctx.allows_domain(*d)) {
            return Ok(CallToolResponse::from(
                ToolError::forbidden(&ctx.trace_id, "This connection was not granted access to this domain.")
                    .into_call_result(),
            ));
        }

        if spec.admin_only && !ctx.user.is_admin() {
            return Ok(CallToolResponse::from(
                ToolError::forbidden(&ctx.trace_id, "Administrator privileges are required.").into_call_result(),
            ));
        }

        if !ctx.principal.has_all_scopes(spec.required_scopes()) {
            return Ok(CallToolResponse::from(
                ToolError::forbidden(
                    &ctx.trace_id,
                    "This connection does not have the required scope for this tool.",
                )
                .into_call_result(),
            ));
        }

        let args: Map<String, Value> = request.arguments.unwrap_or_default();
        let legacy_text_only = ctx.legacy_text_only;
        let trace_id = ctx.trace_id.clone();

        Self::request_scope(&context)?
            .scope(async move {
                let result = match (spec.handler)(ctx, args).await {
                    Ok(value) => {
                        let result = success_result(value, legacy_text_only);
                        let serialized_len = serde_json::to_vec(&result).map(|s| s.len()).unwrap_or(usize::MAX);
                        if serialized_len > Mcp::current().max_response_bytes {
                            ToolError::response_too_large(&trace_id).into_call_result()
                        } else {
                            result
                        }
                    }
                    Err(err) => err.into_call_result(),
                };

                Ok(CallToolResponse::from(result))
            })
            .await
    }
}

/// Shared stateless `StreamableHttpService` instance. Actor identity and permissions are NEVER
/// cached on the service; every request passes a freshly authenticated `McpRequestContext`.
pub fn streamable_service() -> &'static StreamableHttpService<EnanMcpServer, LocalSessionManager> {
    static SERVICE: LazyLock<StreamableHttpService<EnanMcpServer, LocalSessionManager>> = LazyLock::new(|| {
        let config = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_sse_keep_alive(None)
            .with_json_response(true)
            // Host and Origin allowlists are enforced by `validate_mcp_origin_and_host` middleware.
            .disable_allowed_hosts()
            .disable_allowed_origins();
        StreamableHttpService::new(|| Ok(EnanMcpServer), Default::default(), config)
    });
    &SERVICE
}
