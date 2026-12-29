use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::actions::assistant::{self, TemporaryHistoryMessage};
use crate::http::handlers::assistant::refused;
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

    let history = input.history.clone().unwrap_or_default();

    Ok(
        match assistant::stream_reply(user, None, input.message.clone(), history, locale).await? {
            Ok(stream) => stream.into_response(),
            Err(error) => refused(locale, error),
        },
    )
}
