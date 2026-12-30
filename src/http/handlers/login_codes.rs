use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};

use crate::actions::{login_codes, setup, sign_in_methods};
use crate::http::handlers::workspace_setup;
use crate::support::locale::{Locale, sign_in_messages};

#[laravel::input]
#[validate(anyone)]
pub struct RequestLoginCode {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

pub async fn create(request: Request) -> laravel::Result<Response> {
    // ADMIN-B01: a workspace nobody has set up yet has no one to sign in.
    if !setup::is_complete().await? {
        return Ok(redirect!(workspace_setup::create).into_response());
    }
    // ADMIN-B64: a way in that is off has no page.
    if !sign_in_methods::is_enabled("code").await? {
        laravel::abort!(404);
    }

    Ok(inertia::render("auth/LoginCode", props! { messages => sign_in_messages(&request) }).into_response())
}

pub async fn store(form: ValidRequest<RequestLoginCode>) -> laravel::Result<Redirect> {
    if !sign_in_methods::is_enabled("code").await? {
        laravel::abort!(404);
    }

    if !login_codes::request(&form.email, Locale::of(form.request())).await? {
        invalid!(email => "rate_limited");
    }

    Ok(Redirect::back())
}
