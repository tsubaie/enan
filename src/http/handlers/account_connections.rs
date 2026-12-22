use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions::oauth;
use crate::config::mcp;
use crate::models::{OAuthGrant, OAuthGrantPolicy, User};
use crate::support::locale::Locale;

/// MCP-B12: the apps connected to the member's account, and how to connect Claude.
pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    Ok(inertia::render(
        "account/Connections",
        props! {
            address => mcp::resource(),
            connections => oauth::connections(&user).await?,
            messages => Locale::of(&request).messages(&["common", "mcp", "errors"]),
        },
    ))
}

pub async fn destroy(user: Authenticated<User>, grant: OAuthGrant) -> laravel::Result<Redirect> {
    user.authorize(OAuthGrantPolicy::delete, &grant).await?;

    oauth::disconnect(&grant).await?;

    Ok(Redirect::back())
}
