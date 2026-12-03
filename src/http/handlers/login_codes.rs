use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::InvalidInput;
use laravel::{cache, hash, mail, str};

use crate::http::handlers::sessions::sign_in_messages;
use crate::mail::LoginCode;
use crate::models::User;

// Enan's email codes (Enan ADR 0055): six digits, ten minutes, five attempts, stored hashed.
pub const MINUTES: i64 = 10;
pub const MAX_ATTEMPTS: i64 = 5;
const DIGITS: usize = 6;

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
pub async fn store(Valid(form): Valid<RequestLoginCode>) -> laravel::Result<Redirect> {
    let limited = rate_limit::attempt(
        &format!("login-code-send:{}", form.email),
        Limit::per(3, MINUTES.minutes()),
    )
    .await?;

    if limited.is_err() {
        let mut errors = InvalidInput::new();
        errors.add("email", "rate_limited");
        return Err(errors.into());
    }

    if let Some(user) = User::first_where(User::email.eq(&form.email)).await? {
        let code = generate();
        let hashed = hash::make(&code).await?;

        cache::put(&code_key(&user.email), hashed.as_ref(), MINUTES.minutes()).await?;
        cache::forget(&failures_key(&user.email)).await?;

        mail::to(&user.email)
            .queue(LoginCode { code, minutes: MINUTES })
            .await?;
    }

    Ok(Redirect::back().with("status", "login-code-sent"))
}

pub fn code_key(email: &str) -> String {
    format!("login-code:{email}")
}

pub fn failures_key(email: &str) -> String {
    format!("login-code-failures:{email}")
}

// Keeps only the digits of a uniformly random alphanumeric string, so each digit stays uniform.
fn generate() -> String {
    let mut code = String::with_capacity(DIGITS);

    while code.len() < DIGITS {
        code.extend(str::random(32).chars().filter(char::is_ascii_digit));
    }

    code.truncate(DIGITS);
    code
}
