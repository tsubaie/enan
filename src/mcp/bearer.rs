use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::context;
use laravel::prelude::*;

use crate::actions::{audit, oauth};
use crate::config::mcp;
use crate::models::User;

/// MCP-B20: the context value that says whether this connection may change records.
pub const WRITES: &str = "mcp.writes";

/// MCP-B10: `/mcp` knows a member by the app's access token, never by a browser session.
#[singleton]
pub struct Bearer;

impl RequestGuard for Bearer {
    type User = User;

    async fn user(&self, request: &mut Request) -> laravel::Result<Option<User>> {
        let token = request.bearer_token();

        if let Some(token) = token
            && let Some(caller) = oauth::authenticate(token).await?
        {
            context::add_hidden(audit::VIA, caller.app);
            context::add_hidden(WRITES, caller.writes);

            return Ok(Some(caller.user));
        }

        // The header is how Claude finds the sign-in, and learns that a token has run out.
        let mut challenge = format!(
            r#"Bearer resource_metadata="{}", scope="{}""#,
            mcp::address("/.well-known/oauth-protected-resource/mcp"),
            oauth::offered()
                .filter(|scope| *scope != oauth::OFFLINE)
                .collect::<Vec<_>>()
                .join(" "),
        );
        if token.is_some() {
            challenge.push_str(r#", error="invalid_token""#);
        }

        Err(laravel::abort(401).with_header("WWW-Authenticate", challenge))
    }
}
