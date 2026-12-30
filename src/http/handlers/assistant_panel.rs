use laravel::prelude::*;
use serde_json::json;

use crate::actions;
use crate::actions::assistant::{self, AssistantError};
use crate::http::handlers::assistant::{ASSISTANT_MESSAGES, refused};
use crate::models::User;
use crate::support::locale::Locale;
use crate::support::tasks::today;

/// ASST-B16: what the chat panel needs on a page that does not carry it, read when the panel opens.
pub async fn show(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(refused(locale, AssistantError::Disabled));
    }

    Ok(Json(json!({
        "messages": locale.messages(ASSISTANT_MESSAGES),
        "calls": actions::assistant_calls::available_for(&user).await?,
        "assignees": actions::people::assignable().await?,
        "today": today()?.to_string(),
    }))
    .into_response())
}
