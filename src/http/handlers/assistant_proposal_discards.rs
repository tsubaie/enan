use laravel::prelude::*;
use serde_json::json;

use crate::actions::assistant::{self, AssistantError};
use crate::actions::assistant_proposals;
use crate::http::handlers::assistant::refused;
use crate::http::handlers::assistant_proposal_applications::error_response;
use crate::models::{AssistantProposal, User};
use crate::support::locale::Locale;

/// ASST-W02: discard one pending Action Proposal Card without changing any data.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    proposal: AssistantProposal,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(refused(locale, AssistantError::Disabled));
    }

    match assistant_proposals::discard(&user, proposal).await? {
        Ok(view) => Ok(Json(json!({ "proposal": view })).into_response()),
        Err(error) => Ok(error_response(locale, error)),
    }
}
