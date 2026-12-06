use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::ToSpan;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::recovery::{self, Recovery};
use crate::actions::setup;
use crate::http::handlers::{sessions, workspace_setup};
use crate::support::locale::sign_in_messages;

/// ADMIN-B02: the page exists only while the server's operator set a recovery token.
pub async fn create(request: Request) -> laravel::Result<Response> {
    if !recovery::is_offered() {
        laravel::abort!(404);
    }
    // ADMIN-B01: a workspace nobody has set up yet has no one to recover.
    if !setup::is_complete().await? {
        return Ok(redirect!(workspace_setup::create).into_response());
    }

    Ok(inertia::render("auth/Recovery", props! { messages => sign_in_messages(&request) }).into_response())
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

    inertia::flash("status", "recovered")?;

    Ok(redirect!(sessions::create))
}
