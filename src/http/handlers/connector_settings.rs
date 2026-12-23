use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::config::mcp;
use crate::models::{SettingPolicy, User};
use crate::support::locale::Locale;

/// MCP-B22: the connector's two switches. They are saved as any other setting is.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(SettingPolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/Connector",
        props! {
            settings => actions::settings::all().await?,
            address => mcp::resource(),
            connections => actions::oauth::connection_count().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}
