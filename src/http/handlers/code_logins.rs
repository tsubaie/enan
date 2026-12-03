use laravel::auth::Auth;
use laravel::prelude::*;
use laravel::validation::InvalidInput;
use laravel::{cache, hash};

use super::login_codes::{MAX_ATTEMPTS, MINUTES, code_key, failures_key};
use crate::models::User;

#[laravel::input]
#[validate(anyone)]
pub struct SignInWithCode {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    code: String,
}

/// Signs in with an emailed code. A code works once, and five wrong guesses discard it.
pub async fn store(auth: Auth<User>, Valid(form): Valid<SignInWithCode>) -> laravel::Result<Redirect> {
    let key = code_key(&form.email);

    let Some(hashed) = cache::get::<String>(&key).await? else {
        return Err(rejected());
    };

    if !hash::check(&form.code, &hashed).await {
        let failures = cache::increment_or_add(&failures_key(&form.email), 1, MINUTES.minutes()).await?;

        if failures >= MAX_ATTEMPTS {
            cache::forget(&key).await?;
        }

        return Err(rejected());
    }

    // Only the request that removes the code may use it, so two submissions can't both sign in.
    if !cache::forget(&key).await? {
        return Err(rejected());
    }

    let Some(user) = User::first_where(User::email.eq(&form.email)).await? else {
        return Err(rejected());
    };

    auth.login(&user).await?;

    Ok(Redirect::to("/"))
}

fn rejected() -> laravel::Error {
    let mut errors = InvalidInput::new();
    errors.add("code", "That code is wrong or has expired.");
    errors.into()
}
