use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::prelude::*;

use crate::actions::oauth;
use crate::config::mcp;
use crate::models::User;

/// MCP-B10: `/mcp` knows a member by the app's access token, never by a browser session.
#[singleton]
pub struct Bearer;

impl RequestGuard for Bearer {
    type User = User;

    async fn user(&self, request: &mut Request) -> laravel::Result<Option<User>> {
        let token = request.bearer_token();

        if let Some(token) = token
            && let Some(user) = oauth::authenticate(token).await?
        {
            return Ok(Some(user));
        }

        // The header is how Claude finds the sign-in, and learns that a token has run out.
        let mut challenge = format!(
            r#"Bearer resource_metadata="{}", scope="{}""#,
            mcp::address("/.well-known/oauth-protected-resource/mcp"),
            oauth::READ,
        );
        if token.is_some() {
            challenge.push_str(r#", error="invalid_token""#);
        }

        Err(laravel::abort(401).with_header("WWW-Authenticate", challenge))
    }
}
