use laravel::auth::Auth;
use laravel::context;
use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;

use crate::actions::settings;
use crate::ai::providers;
use crate::http::handlers::sessions;
use crate::models::User;
use crate::support::settings::{
    ACCENT, AI_ACCESS, AI_ACCESS_MEMBERS, AI_ASSISTANT_AVATAR, AI_ASSISTANT_CHAT_ENABLED, AI_ASSISTANT_NAME,
    AI_ENABLED, AI_SEMANTIC_SEARCH_ENABLED, ARABIC_NUMERALS, ASSISTANT_BUTTON, ASSISTANT_CAPTIONS, GLOW, NAME, PALETTE,
    TASKS_VIEW, THEME, TIMEZONE, USER_NUMERALS, WALLPAPER,
};

/// ADMIN-B07: what every page needs of the settings is read once a request, in one query, so
/// "today" follows the workspace's time zone at once wherever it is asked for.
#[middleware]
pub async fn apply_workspace_settings(
    member: Option<Authenticated<User>>,
    request: Request,
    next: Next,
) -> laravel::Result<Response> {
    let keys = [
        TIMEZONE,
        NAME,
        WALLPAPER,
        PALETTE,
        GLOW,
        ACCENT,
        TASKS_VIEW,
        ARABIC_NUMERALS,
        AI_ENABLED,
        AI_ACCESS,
        AI_ACCESS_MEMBERS,
        AI_SEMANTIC_SEARCH_ENABLED,
        AI_ASSISTANT_CHAT_ENABLED,
        AI_ASSISTANT_AVATAR,
        AI_ASSISTANT_NAME,
    ];
    let mut ai_access: Option<String> = None;
    let mut ai_access_members: Option<serde_json::Value> = None;

    for (key, value) in settings::for_request(&keys, member.as_deref()).await? {
        if key == AI_ACCESS {
            ai_access = value.as_str().map(str::to_owned);
            continue;
        }
        if key == AI_ACCESS_MEMBERS {
            ai_access_members = Some(value);
            continue;
        }
        // A null is "not chosen" (the tasks view is then worked out), which is the same as no value.
        if !value.is_null()
            && let Some(key) = keys
                .iter()
                .chain(&[THEME, USER_NUMERALS, ASSISTANT_BUTTON, ASSISTANT_CAPTIONS])
                .find(|known| **known == key)
        {
            context::add_hidden(key, value);
        }
    }

    // AI-B14: the page is told AI is on only for a member who may use it.
    if context::get_hidden::<bool>(AI_ENABLED) == Some(true)
        && let Some(member) = member.as_deref()
        && !providers::allows_from(member, ai_access.as_deref(), ai_access_members.as_ref())
    {
        context::add_hidden(AI_ENABLED, false);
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

/// MOBILE-B05: a deactivated member is refused at their next request. It ends no session: a token has none.
#[middleware]
pub async fn refuse_inactive(member: Authenticated<User>, request: Request, next: Next) -> laravel::Result<Response> {
    laravel::abort_unless(member.is_active, 401)?;

    Ok(next.run(request).await)
}
