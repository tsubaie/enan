use laravel::prelude::*;
use laravel::task;
use laravel::validation::ValidRequest;
use tokio::sync::oneshot;

use crate::actions::assistant_calls::{self, Report};
use crate::http::handlers::assistant::refused;
use crate::models::{AssistantCall, AssistantCallPolicy, AssistantThread, AssistantThreadPolicy, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authorize(AssistantThreadPolicy::update, route))]
pub struct StartCallInput {
    /// The browser's WebRTC offer.
    #[validate(required, max_length(20000))]
    pub offer: String,
}

#[laravel::input]
#[validate(authorize(AssistantCallPolicy::update, route))]
pub struct ReportInput {
    pub report: Option<Report>,
}

/// ASST-C07: start a voice call in a chat.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    thread: AssistantThread,
    input: ValidRequest<StartCallInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());

    Ok(
        match assistant_calls::start(&user, thread, &input.offer, locale).await? {
            Ok(connection) => (StatusCode::CREATED, Json(connection)).into_response(),
            Err(error) => refused(locale, error),
        },
    )
}

/// ASST-C09, ASST-C10: the browser says it is still there, with what was said and used so far.
pub async fn update(
    Authenticated(user): Authenticated<User>,
    call: AssistantCall,
    input: ValidRequest<ReportInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());
    let report = input.report.clone().unwrap_or_default();

    Ok(match assistant_calls::keep_alive(&user, &call, report).await? {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => refused(locale, error),
    })
}

/// ASST-C06: end a call and return its card.
pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    call: AssistantCall,
    input: ValidRequest<ReportInput>,
) -> laravel::Result<Response> {
    let report = input.report.clone();
    let (done, ended) = oneshot::channel();
    // A page that closes sends this and is gone. The framework drops a request nobody waits for, so it runs beside it.
    task::background(async move {
        let _ = done.send(assistant_calls::finish(&user, &call, report).await?);
        Ok(())
    })?;

    Ok(match ended.await {
        Ok(ended) => Json(ended).into_response(),
        // The task failed, and reported why.
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    })
}
