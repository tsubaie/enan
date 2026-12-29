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

/// Restore a soft-deleted Assistant thread from Trash (`ASST-B01`, Undo toast / Trash view).
pub async fn store(
    Authenticated(user): Authenticated<User>,
    thread: AssistantThread,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    let restored = assistant::restore_thread(&user, thread).await?;
    Ok(Json(json!({ "thread": restored })).into_response())
}

/// Permanently delete a trashed Assistant thread (`ASST-B01`).
pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    thread: AssistantThread,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    assistant::force_delete_thread(&user, thread).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}
