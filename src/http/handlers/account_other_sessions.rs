use laravel::auth::Auth;
use laravel::db;
use laravel::hash::Password;
use laravel::prelude::*;
use laravel::validation::{InvalidInput, invalid};

use super::account_passwords::{clear_current_attempts, hold_current, record_wrong_current, take_current_attempt};
use crate::actions::mobile;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct SignOutElsewhere {
    #[validate(required)]
    current: Password,
}

/// ACCT-B03: "Sign out everywhere else" delegates directly to the framework's `logout_other_devices`,
/// checking the password once and invalidating other sessions without emitting `PasswordUpdated`.
/// MOBILE-B11: it leaves the phones' tokens, so those are ended beside it.
pub async fn destroy(
    auth: Auth<User>,
    user: Authenticated<User>,
    Valid(input): Valid<SignOutElsewhere>,
) -> laravel::Result<Redirect> {
    take_current_attempt(&user, "current").await?;

    let ended = db::transaction(async |_| {
        hold_current(&user).await?;
        auth.logout_other_devices(&input.current).await?;
        mobile::end_all(&user).await
    })
    .await;

    match ended {
        Ok(_) => {}
        Err(error) if error.is::<InvalidInput>() => {
            record_wrong_current(&user).await?;
            invalid!(current => "current_wrong");
        }
        Err(error) => return Err(error),
    }

    clear_current_attempts(&user).await?;

    Ok(Redirect::back())
}
