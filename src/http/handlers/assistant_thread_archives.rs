use laravel::prelude::*;
use serde_json::json;

use crate::actions::assistant;
use crate::models::{AssistantThread, User};
use crate::support::locale::Locale;

fn disabled(locale: Locale) -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "code": "assistant_disabled",
            "message": locale.message("assistant", "featureDisabled"),
        })),
    )
        .into_response()
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    thread: AssistantThread,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    let thread = assistant::set_archived(&user, thread, true).await?;
    Ok(Json(json!({ "archived_at": thread.archived_at })).into_response())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    thread: AssistantThread,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    let thread = assistant::set_archived(&user, thread, false).await?;
    Ok(Json(json!({ "archived_at": thread.archived_at })).into_response())
}
