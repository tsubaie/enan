use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;

use crate::actions::assistant_calls::{self, ToolRequest};
use crate::http::handlers::assistant::refused;
use crate::models::{AssistantCall, AssistantCallPolicy, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authorize(AssistantCallPolicy::update, route))]
pub struct RunToolInput {
    #[validate(required, max_length(200))]
    pub id: String,
    #[validate(required, max_length(100))]
    pub name: String,
    #[validate(max_length(100000))]
    pub arguments: Option<String>,
    #[validate(max_length(4000))]
    pub said: Option<String>,
    pub shown: Option<Vec<Uuid>>,
}

/// ASST-C05, ASST-C08: run a tool the voice asked the browser for.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    call: AssistantCall,
    input: ValidRequest<RunToolInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());
    let request = ToolRequest {
        id: input.id.clone(),
        name: input.name.clone(),
        arguments: input.arguments.clone().unwrap_or_default(),
        said: input.said.clone().unwrap_or_default(),
        shown: input.shown.clone().unwrap_or_default(),
    };

    Ok(match assistant_calls::run_tool(&user, &call, request, locale).await? {
        Ok(answer) => Json(answer).into_response(),
        Err(error) => refused(locale, error),
    })
}
