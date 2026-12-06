use laravel::auth::Auth;
use laravel::context;
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;

use crate::actions::settings;
use crate::http::handlers::sessions;
use crate::models::User;

/// The hidden context value that carries the workspace's time zone through a request (ADMIN-B07).
pub const TIMEZONE: &str = "workspace.timezone";

/// The workspace's name, when an administrator saved one; its wallpaper (ADMIN-B42); the tasks
/// view an administrator chose; workspace numerals; and the member's own theme & numerals (ACCT-B04).
pub const NAME: &str = "workspace.name";
pub const WALLPAPER: &str = "workspace.wallpaper";
pub const TASKS_VIEW: &str = "tasks.default_view";
pub const ARABIC_NUMERALS: &str = "workspace.arabic_numerals";
pub const THEME: &str = "user.theme";
pub const USER_NUMERALS: &str = "user.numerals";

/// ADMIN-B07: what every page needs of the settings is read once a request, in one query, so
/// "today" follows the workspace's time zone at once wherever it is asked for.
#[middleware]
pub async fn apply_workspace_settings(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    let member = auth.user().await?;
    let keys = [TIMEZONE, NAME, WALLPAPER, TASKS_VIEW, ARABIC_NUMERALS];

    for (key, value) in settings::for_request(&keys, member.as_ref()).await? {
        // A null is "not chosen" (the tasks view is then worked out), which is the same as no value.
        if !value.is_null()
            && let Some(key) = keys.iter().chain(&[THEME, USER_NUMERALS]).find(|known| **known == key)
        {
            context::add_hidden(key, value);
        }
    }

    Ok(next.run(request).await)
}

/// ADMIN-B03: a deactivated member is signed out at their next request, whatever keeps the session.
#[middleware]
pub async fn ensure_active(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if auth.user().await?.is_some_and(|user| !user.is_active) {
        auth.logout().await?;

        return Ok(redirect!(sessions::create).into_response());
    }

    Ok(next.run(request).await)
}
