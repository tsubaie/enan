use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::json;

use crate::actions::assistant::{self, AssistantError};
use crate::models::{AssistantThread, AssistantThreadPolicy, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authorize(AssistantThreadPolicy::update, route))]
pub struct SendMessageInput {
    #[validate(required, max_length(8000))]
    pub message: String,
}

/// ASST-B04: stream one Executive Assistant reply over Server-Sent Events.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    thread: AssistantThread,
    input: ValidRequest<SendMessageInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());

    match assistant::stream_reply(user, thread, input.message.clone(), locale).await? {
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
