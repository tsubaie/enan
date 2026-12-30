use laravel::auth::Auth;
use laravel::db;
use laravel::hash::{self, Password};
use laravel::inertia;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::ToSpan;
use laravel::validation::{InvalidInput, ValidRequest, invalid};

use crate::actions;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct ChangePassword {
    #[validate(required)]
    pub current: Password,
    #[validate(required, min_length(12), max_length(256))]
    pub password: Password,
}

fn current_password_key(user: &User) -> String {
    format!("current-password:{}", user.id)
}

/// ACCT-B02: five wrong current passwords in fifteen minutes close the check, so a stolen session
/// cannot guess its way to a new password or sign out other devices.
pub(super) async fn take_current_attempt(user: &User, field: &'static str) -> laravel::Result<()> {
    let limit = Limit::per(5, 15.minutes());
    let key = current_password_key(user);

    // Counted before the check, so guesses sent all at once stay within the limit.
    if rate_limit::attempt(&key, limit).await?.is_err() {
        return Err(laravel::Error::new(
            429,
            InvalidInput::new().with(field, "rate_limited"),
        ));
    }

    Ok(())
}

pub(super) async fn clear_current_attempts(user: &User) -> laravel::Result<()> {
    rate_limit::clear(&current_password_key(user)).await
}

pub(super) async fn record_wrong_current(user: &User) -> laravel::Result<()> {
    actions::sign_in_methods::record_failure(&user.email, "password").await
}

pub(super) async fn check_current(user: &User, current: &Password) -> laravel::Result<()> {
    take_current_attempt(user, "current").await?;

    if !hash::check(current, &user.password).await {
        record_wrong_current(user).await?;
        invalid!(current => "current_wrong");
    }

    clear_current_attempts(user).await?;

    Ok(())
}

/// First in the transaction that saves a password: the one checked above must still be the member's.
pub(super) async fn hold_current(user: &User) -> laravel::Result<()> {
    if !actions::users::lock_unchanged(user).await? {
        invalid!(current => "current_wrong");
    }

    Ok(())
}

/// ACCT-B02: the session that changed the password is kept; every other one is signed out, and every phone (MOBILE-B11).
pub async fn update(
    auth: Auth<User>,
    user: Authenticated<User>,
    input: ValidRequest<ChangePassword>,
) -> laravel::Result<Redirect> {
    check_current(&user, &input.current).await?;

    // Capture the current ID before rotation so the outgoing current row is not counted as another browser.
    let current = input.request().session()?.id();

    let ended = db::transaction(async |_| {
        hold_current(&user).await?;
        auth.update_password(&input.password).await?;
        actions::account::password_changed(&user).await?;

        Ok(actions::account::end_other_sessions(&user, &current).await? + actions::mobile::end_all(&user).await?)
    })
    .await?;

    inertia::flash("sessions_ended", ended)?;

    Ok(Redirect::back())
}
