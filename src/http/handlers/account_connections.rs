use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions::oauth;
use crate::config::mcp::Mcp;
use crate::models::{OAuthGrant, OAuthGrantPolicy, User};
use crate::support::locale::Locale;

/// Account → Connected apps (`GET /account/connections`).
pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    let connections = oauth::list_for_user(user.id).await?;
    let mcp_enabled = Mcp::current().validated().is_ok();

    Ok(inertia::render(
        "account/Connections",
        props! {
            mcp_enabled => mcp_enabled,
            connections => connections,
            messages => Locale::of(&request).messages(&["common", "account", "mcp", "errors"]),
        },
    ))
}

/// Immediately disconnects one connected app and invalidates its access and refresh tokens across replicas.
pub async fn destroy(user: Authenticated<User>, grant: OAuthGrant) -> laravel::Result<Redirect> {
    user.authorize(OAuthGrantPolicy::revoke, &grant).await?;

    let _ = oauth::revoke_grant(grant.id, user.id).await?;
    inertia::flash("status", "connection-revoked")?;

    Ok(Redirect::back())
}
