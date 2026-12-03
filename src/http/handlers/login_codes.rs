use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};

use crate::actions::login_codes::MINUTES;
use crate::http::handlers::sessions::sign_in_messages;
use crate::jobs::SendLoginCode;
use crate::support::locale::Locale;

#[laravel::input]
#[validate(anyone)]
pub struct RequestLoginCode {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

pub async fn create(request: Request) -> Page {
    inertia::render("auth/LoginCode", props! { messages => sign_in_messages(&request) })
}

/// Emails a sign-in code. The response is the same whether or not the address has an account.
pub async fn store(form: ValidRequest<RequestLoginCode>) -> laravel::Result<Redirect> {
    let limited = rate_limit::attempt(
        &format!("login-code-send:{}", form.email),
        Limit::per(3, MINUTES.minutes()),
    )
    .await?;

    if limited.is_err() {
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
