use std::sync::Arc;
use std::time::Instant;

use laravel::context::Context;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, ListToolsResult,
    PaginatedRequestParams, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler};

use super::tools::{self, ToolError};
use crate::config::mcp;
use crate::models::User;

const INSTRUCTIONS: &str = "Enan is an executive office's workspace: tasks, notes, committees, KPIs and people. \
    Results hold only what the signed-in member may see. Lists are paged; `last_page` says how many pages there are. \
    Use `search` or a list to find a record's id, then the matching `_get` tool to read it in full.";

pub struct Server;

/// Stateless: each message stands alone, so any instance of the app can answer it.
pub fn service() -> StreamableHttpService<Server, LocalSessionManager> {
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_sse_keep_alive(None)
        .with_json_response(true)
        // The framework already answers only for the host in APP_URL. A browser page elsewhere is refused here.
        .disable_allowed_hosts()
        .with_allowed_origins([mcp::address("")]);

    StreamableHttpService::new(|| Ok(Server), Arc::default(), config)
}

fn from_request<T: Clone + Send + Sync + 'static>(context: &RequestContext<RoleServer>) -> Result<T, ErrorData> {
    context
        .extensions
        .get::<http::request::Parts>()
        .and_then(|parts| parts.extensions.get::<T>())
        .cloned()
        .ok_or_else(|| ErrorData::internal_error("The request has no signed-in member.", None))
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("enan", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools::all()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let user: User = from_request(&context)?;
        let scope: Context = from_request(&context)?;
        let Some(tool) = tools::all().into_iter().find(|tool| tool.name == request.name) else {
            return Err(ErrorData::invalid_params("Unknown tool.", None));
        };
        let started = Instant::now();
        let result = scope
            .scope(async {
                tools::call(&tool, &user, request.arguments.unwrap_or_default())
                    .await
                    .map_err(|error| match error {
                        ToolError::Refused(refusal) => refusal,
                        // MCP-B15: the details are for the operator, not for Claude.
                        ToolError::Failed(error) => {
                            laravel::report(error);
                            tools::Refusal::new("unavailable", "Enan could not answer. Try again shortly.")
                        }
                    })
            })
            .await;

        // MCP-B15: which tool and how it went, never what was asked or answered.
        tracing::info!(
            tool = %tool.name,
            user_id = %user.id,
            outcome = result.as_ref().err().map_or("ok", |refusal| refusal.code),
            duration_ms = started.elapsed().as_millis() as u64,
            "mcp tool called",
        );

        Ok(match result {
            Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
            Err(refusal) => CallToolResult::error(vec![ContentBlock::text(refusal.to_json())]),
        }
        .into())
    }
}
