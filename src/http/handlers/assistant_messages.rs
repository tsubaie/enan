use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::actions::assistant;
use crate::http::handlers::assistant::refused;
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

    Ok(
        match assistant::stream_reply(user, Some(thread), input.message.clone(), Vec::new(), locale).await? {
            Ok(stream) => stream.into_response(),
            Err(error) => refused(locale, error),
        },
    )
}
