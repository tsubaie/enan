use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::assistant::{self, AssistantError, TemporaryHistoryMessage};
use crate::models::User;
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authenticated)]
pub struct SendTemporaryMessageInput {
    #[validate(required, max_length(8000))]
    pub message: String,
    pub history: Option<Vec<TemporaryHistoryMessage>>,
}

/// ASST-B08: stream one ephemeral Executive Assistant reply over SSE with zero database persistence.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<SendTemporaryMessageInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());

    match assistant::stream_temporary_reply(
        user,
        input.message.clone(),
        input.history.clone().unwrap_or_default(),
        locale,
    )
    .await?
    {
        Ok(stream) => Ok(stream.into_response()),
        Err(error) => {
            let (status, key) = match error {
                AssistantError::Disabled => (StatusCode::FORBIDDEN, "featureDisabled"),
                AssistantError::BudgetReached => (StatusCode::TOO_MANY_REQUESTS, "budgetReached"),
                AssistantError::NotConfigured => (StatusCode::SERVICE_UNAVAILABLE, "notConfigured"),
                AssistantError::DestinationBlocked(_) => (StatusCode::SERVICE_UNAVAILABLE, "destinationBlocked"),
            };

            Ok((
                status,
                Json(json!({
                    "code": error.code(),
                    "message": locale.message("assistant", key),
                })),
            )
                .into_response())
        }
    }
}
