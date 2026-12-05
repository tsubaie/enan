use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::ValidRequest;

use super::account_passwords::check_current;
use crate::actions;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct SignOutElsewhere {
    #[validate(required)]
    current: Password,
}

/// ACCT-B03: "Sign out everywhere else". The framework ends other sessions by re-hashing the
/// password, which is why it asks for the password.
pub async fn destroy(
    auth: Auth<User>,
    user: Authenticated<User>,
    input: ValidRequest<SignOutElsewhere>,
) -> laravel::Result<Redirect> {
    check_current(&user, &input.current).await?;

    auth.update_password(&input.current).await?;

    let ended = actions::account::end_other_sessions(&user, &input.request().session()?.id()).await?;

    inertia::flash("sessions_ended", ended)?;

    Ok(Redirect::back())
}
