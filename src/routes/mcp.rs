use laravel::auth::Authenticate;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{mcp, oauth_clients, oauth_metadata, oauth_revocations, oauth_tokens};
use crate::http::middleware::{apply_workspace_settings, ensure_mcp_enabled};
use crate::mcp::Bearer;

/// What Claude itself calls: no session, no cookies and no CSRF token. The pages a member sees are in `web`.
pub fn routes(route: &mut Router) {
    route.middleware(ensure_mcp_enabled).group(|route| {
        route.get("/.well-known/oauth-protected-resource/mcp", oauth_metadata::index);
        route.get("/.well-known/oauth-authorization-server", oauth_metadata::show);

        route
            .post("/oauth/register", oauth_clients::store)
            .middleware(Throttle::per_minute(20).bucket("oauth-register"));
        route
            .post("/oauth/token", oauth_tokens::store)
            .middleware(Throttle::per_minute(120).bucket("oauth-token"));
        route
            .post("/oauth/revoke", oauth_revocations::store)
            .middleware(Throttle::per_minute(60).bucket("oauth-revoke"));
        route.post("/mcp", mcp::store).middleware((
            Authenticate::via::<Bearer>(),
            Throttle::per_minute(240).bucket("mcp"),
            apply_workspace_settings,
        ));
    });
}
