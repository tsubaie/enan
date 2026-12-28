use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::{InvalidInput, invalid};

use super::account_passwords::{clear_current_attempts, record_wrong_current, take_current_attempt};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct SignOutElsewhere {
    #[validate(required)]
    current: Password,
}

/// ACCT-B03: "Sign out everywhere else" delegates directly to the framework's `logout_other_devices`,
/// checking the password once and invalidating other sessions without emitting `PasswordUpdated`.
pub async fn destroy(
    auth: Auth<User>,
    user: Authenticated<User>,
    Valid(input): Valid<SignOutElsewhere>,
) -> laravel::Result<Redirect> {
    take_current_attempt(&user, "current").await?;

    match auth.logout_other_devices(&input.current).await {
        Ok(()) => {}
        Err(error) if error.is::<InvalidInput>() => {
            record_wrong_current(&user).await?;
            invalid!(current => "current_wrong");
        }
        Err(error) => return Err(error),
    }

    clear_current_attempts(&user).await?;

    Ok(Redirect::back())
}
