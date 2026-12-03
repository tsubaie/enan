use laravel::prelude::*;
use laravel::{cache, hash, mail, str};

use crate::mail::LoginCode;
use crate::models::User;
use crate::support::locale::Locale;

// Enan's email codes (Enan ADR 0055): six digits, ten minutes, five attempts, stored hashed...
pub const MINUTES: i64 = 10;
pub const MAX_ATTEMPTS: i64 = 5;
const DIGITS: usize = 6;

/// Emails a new code to the account at `email`, replacing any earlier one. Does nothing without an account.
pub async fn send(email: &str, locale: Locale) -> laravel::Result<()> {
    let Some(user) = User::first_where(User::email.eq(email)).await? else {
        return Ok(());
    };

    let code = generate();
    let hashed = hash::make(&code).await?;

    cache::put(&code_key(&user.email), hashed.as_ref(), MINUTES.minutes()).await?;
    cache::forget(&attempts_key(&user.email)).await?;

    mail::to(&user.email)
        .queue(LoginCode {
            code,
            minutes: MINUTES,
            locale,
        })
        .await?;

    Ok(())
}

/// Spends one attempt and reports whether `code` is the one emailed to `email`. A code works once.
pub async fn redeem(email: &str, code: &str) -> laravel::Result<bool> {
    let key = code_key(email);

    let Some(hashed) = cache::get::<String>(&key).await? else {
        // Hashing anyway keeps an address without a code from answering faster than one with a code...
        hash::make(code).await?;
        return Ok(false);
    };

    // Counting before checking keeps guesses sent all at once within the limit...
    let attempts = cache::increment_or_add(&attempts_key(email), 1, MINUTES.minutes()).await?;

    if attempts > MAX_ATTEMPTS {
        cache::forget(&key).await?;
        return Ok(false);
    }

    if !hash::check(code, &hashed).await {
        if attempts == MAX_ATTEMPTS {
            cache::forget(&key).await?;
        }

        return Ok(false);
    }

    // Only the request that removes the code may use it, so two submissions can't both sign in...
    cache::forget(&key).await
}

pub fn code_key(email: &str) -> String {
    format!("login-code:{email}")
}

pub fn attempts_key(email: &str) -> String {
    format!("login-code-attempts:{email}")
}

// Keeps only the digits of a uniformly random alphanumeric string, so each digit stays uniform...
fn generate() -> String {
    let mut code = String::with_capacity(DIGITS);

    while code.len() < DIGITS {
        code.extend(str::random(32).chars().filter(char::is_ascii_digit));
    }

    code.truncate(DIGITS);
    code
}
