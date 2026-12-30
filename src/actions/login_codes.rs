use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::{cache, hash, mail, str};

use crate::actions::settings;
use crate::jobs::SendLoginCode;
use crate::mail::LoginCode;
use crate::models::User;
use crate::support::locale::Locale;

pub const MINUTES: i64 = 10;
pub const MAX_ATTEMPTS: i64 = 5;
const DIGITS: usize = 6;
const PER_WINDOW: u32 = 3;
const DAILY: u32 = 10;

/// Queues a code for this address, whether or not it is a member's. `false` when it has asked too often.
pub async fn request(email: &str, locale: Locale) -> laravel::Result<bool> {
    let window = Limit::per(PER_WINDOW, MINUTES.minutes());

    // Each code allows five guesses, so the codes sent in a day bound the guesses made in a day.
    // A request the first limit refused sends no code, so it is not counted against the day.
    if rate_limit::attempt(&format!("login-code-send:{email}"), window)
        .await?
        .is_err()
        || rate_limit::attempt(&format!("login-code-day:{email}"), Limit::per_day(DAILY))
            .await?
            .is_err()
    {
        return Ok(false);
    }

    SendLoginCode {
        email: email.to_owned(),
        locale,
    }
    .dispatch()
    .await?;

    Ok(true)
}

pub async fn send(email: &str, locale: Locale) -> laravel::Result<()> {
    let Some(user) = active(email).await? else {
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
            workspace: settings::text("workspace.name").await?,
        })
        .await?;

    Ok(())
}

/// The active member the code signs in, or `None` when it is wrong, used up or expired.
pub async fn redeem(email: &str, code: &str) -> laravel::Result<Option<User>> {
    if !spend(email, code).await? {
        return Ok(None);
    }

    active(email).await
}

async fn active(email: &str) -> laravel::Result<Option<User>> {
    User::first_where(User::email.eq(email) & User::is_active.eq(true)).await
}

async fn spend(email: &str, code: &str) -> laravel::Result<bool> {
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
