use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};

use crate::actions::login_codes::MINUTES;
use crate::actions::{setup, sign_in_methods};
use crate::http::handlers::workspace_setup;
use crate::jobs::SendLoginCode;
use crate::support::locale::{Locale, sign_in_messages};

const DAILY: u32 = 10;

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

    let limited = rate_limit::attempt(
        &format!("login-code-send:{}", form.email),
        Limit::per(3, MINUTES.minutes()),
    )
    .await?;

    // Each code allows five guesses, so the codes sent in a day bound the guesses made in a day.
    // A request the first limit refused sends no code, so it is not counted against the day.
    if limited.is_err()
        || rate_limit::attempt(&format!("login-code-day:{}", form.email), Limit::per_day(DAILY))
            .await?
            .is_err()
    {
        invalid!(email => "rate_limited");
    }

    SendLoginCode {
        email: form.email.clone(),
        locale: Locale::of(form.request()),
    }
    .dispatch()
    .await?;

    Ok(Redirect::back().with("status", "login-code-sent"))
}
