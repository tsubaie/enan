use std::sync::LazyLock;

use laravel::http::{Request, Response};
use laravel::testing::prelude::*;
use rmcp::model::{InitializeRequestParams, InitializeResult, ServerCapabilities};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde_json::json;
use tower::ServiceExt;

#[derive(Clone)]
struct Marker(String);

struct SpikeServer;

impl ServerHandler for SpikeServer {
    async fn initialize(
        &self,
        _request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        let marker = context
            .extensions
            .get::<http::request::Parts>()
            .and_then(|parts| parts.extensions.get::<Marker>())
            .expect("Laravel request extension");

        Ok(InitializeResult::new(ServerCapabilities::default()).with_instructions(&marker.0))
    }
}

async fn handle_mcp(mut request: Request) -> Response {
    static SERVICE: LazyLock<StreamableHttpService<SpikeServer, LocalSessionManager>> = LazyLock::new(|| {
        let config = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_sse_keep_alive(None)
            .with_json_response(true);
        StreamableHttpService::new(|| Ok(SpikeServer), Default::default(), config)
    });

    let marker = Marker(format!("server:{}", request.header("x-spike-marker").unwrap()));
    request.extensions_mut().insert(marker);
    let Ok(response) = SERVICE.clone().oneshot(request.into_http()).await;
    Response::from_http(response.map(axum::body::Body::new))
}

fn mcp_spike_app() -> Application {
    app::testing::configure()
        .with_routing(|routing, _| {
            routing.routes(|router| {
                router.post("/mcp", handle_mcp);
            });
        })
        .create()
}

fn initialize(id: u64) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "enan-mcp-spike", "version": "0.1.0"},
        },
    })
    .to_string()
}

#[laravel::test]
async fn mcp_s01_normal_app_does_not_expose_mcp(app: Application) -> laravel::Result<()> {
    app.post("/mcp")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream")
        .body(initialize(1))
        .await
        .assert_not_found();
    app.get("/mcp").await.assert_not_found();
    Ok(())
}

#[laravel::test(app = mcp_spike_app)]
async fn mcp_s02_stateless_initialize_preserves_per_request_extension(app: Application) -> laravel::Result<()> {
    for (id, marker) in [(1, "alice"), (2, "bob")] {
        app.post("/mcp")
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("x-spike-marker", marker)
            .body(initialize(id))
            .await
            .assert_ok()
            .assert_header("content-type", "application/json")
            .assert_header_missing("mcp-session-id")
            .assert_json_path("jsonrpc", "2.0")
            .assert_json_path("id", id)
            .assert_json_path("result.instructions", format!("server:{marker}"))
            .assert_json_missing_path("error")
            .assert_json_missing_path("result.capabilities.tools");
    }
    Ok(())
}
