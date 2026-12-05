use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::ToSpan;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::recovery::{self, Recovery};
use crate::http::handlers::sessions;
use crate::support::locale::sign_in_messages;

/// ADMIN-B02: the page exists only while the server's operator set a recovery token.
pub async fn create(request: Request) -> laravel::Result<Page> {
    if !recovery::is_offered() {
        laravel::abort!(404);
    }

    Ok(inertia::render(
        "auth/Recovery",
        props! { messages => sign_in_messages(&request) },
    ))
}

pub async fn store(input: ValidRequest<Recovery>) -> laravel::Result<Redirect> {
    if !recovery::is_offered() {
        laravel::abort!(404);
    }

    // ADMIN-B22: throttled on the client's address alone. The secret guessed is the installation's
    // token, so an email bucket would only let a stranger lock a named administrator out.
    let key = format!("recovery:{}", input.request().ip());

    if rate_limit::attempt(&key, Limit::per(5, 15.minutes())).await?.is_err() {
        invalid!(token => "rate_limited");
    }
    if let Err(reason) = recovery::recover(&input).await? {
        invalid!(token => reason);
    }

    Ok(redirect!(sessions::create).with("status", "recovered"))
}
