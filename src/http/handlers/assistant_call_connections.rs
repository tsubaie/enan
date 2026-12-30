use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::actions::assistant_calls::{self, Report};
use crate::http::handlers::assistant::refused;
use crate::models::{AssistantCall, AssistantCallPolicy, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authorize(AssistantCallPolicy::update, route))]
pub struct ReconnectInput {
    #[validate(required, max_length(20000))]
    pub offer: String,
    pub report: Option<Report>,
}

/// ASST-C07: join a call again after its connection was lost.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    call: AssistantCall,
    input: ValidRequest<ReconnectInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());
    let report = input.report.clone().unwrap_or_default();

    Ok(
        match assistant_calls::reconnect(&user, call, &input.offer, report, locale).await? {
            Ok(connection) => Json(connection).into_response(),
            Err(error) => refused(locale, error),
        },
    )
}
