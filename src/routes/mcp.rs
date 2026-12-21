use laravel::auth::Authenticate;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{mcp, oauth_clients, oauth_metadata, oauth_revocations, oauth_tokens};
use crate::http::middleware::{apply_mcp_workspace_settings, validate_mcp_origin_and_host};
use crate::services::mcp_auth::McpBearer;

/// Stateless OAuth 2.1 discovery/DCR/token/revocation and Streamable HTTP `/mcp` routes.
/// Registered via `routing.routes(...)` so there is no session, no CSRF, no Inertia, and no `/api` prefix.
pub fn routes(route: &mut Router) {
    route.get(
        "/.well-known/oauth-protected-resource/mcp",
        oauth_metadata::protected_resource,
    );
    route.get(
        "/.well-known/oauth-protected-resource",
        oauth_metadata::protected_resource,
    );
    route.get(
        "/.well-known/oauth-authorization-server",
        oauth_metadata::authorization_server,
    );

    route
        .post("/oauth/register", oauth_clients::store)
        .middleware(Throttle::per_minute(20).bucket("mcp-dcr"));

    route
        .post("/oauth/token", oauth_tokens::store)
        .middleware(Throttle::per_minute(120).bucket("mcp-token"));

    route
        .post("/oauth/revoke", oauth_revocations::store)
        .middleware(Throttle::per_minute(60).bucket("mcp-revoke"));

    route
        .middleware((
            validate_mcp_origin_and_host,
            Authenticate::via::<McpBearer>(),
            apply_mcp_workspace_settings,
            Throttle::per_minute(240).bucket("mcp-rpc"),
        ))
        .group(|route| {
            route.post("/mcp", mcp::handle_post);
            route.get("/mcp", mcp::method_not_allowed);
            route.delete("/mcp", mcp::method_not_allowed);
        });
}
