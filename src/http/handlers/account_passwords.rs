use laravel::auth::Auth;
use laravel::hash::{self, Password};
use laravel::inertia;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::ToSpan;
use laravel::validation::{ValidRequest, invalid};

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

/// ACCT-B02: five wrong current passwords in fifteen minutes close the check, so a stolen session
/// cannot guess its way to a new password.
pub(super) async fn check_current(user: &User, current: &Password) -> laravel::Result<()> {
    let limit = Limit::per(5, 15.minutes());
    let key = format!("current-password:{}", user.id);

    // Counted before the check, so guesses sent all at once stay within the limit.
    if rate_limit::attempt(&key, limit).await?.is_err() {
        invalid!(current => "rate_limited");
    }
    if !hash::check(current, &user.password).await {
        actions::sign_in_methods::record_failure(&user.email, "password").await?;
        invalid!(current => "current_wrong");
    }

    rate_limit::clear(&key).await?;

    Ok(())
}

/// ACCT-B02: the session that changed the password is kept; every other one is signed out.
pub async fn update(
    auth: Auth<User>,
    user: Authenticated<User>,
    input: ValidRequest<ChangePassword>,
) -> laravel::Result<Redirect> {
    check_current(&user, &input.current).await?;

    auth.update_password(&input.password).await?;
    actions::account::password_changed(&user).await?;

    let ended = actions::account::end_other_sessions(&user, &input.request().session()?.id()).await?;

    inertia::flash("sessions_ended", ended)?;

    Ok(Redirect::back())
}
