use laravel::prelude::*;
use laravel::validation::invalid;

use super::account_passwords::check_current;
use crate::actions;
use crate::actions::account::ChangeEmail;
use crate::models::User;

/// ACCT-B01: the email is half of the sign-in, so changing it takes the current password.
pub async fn update(user: Authenticated<User>, Valid(input): Valid<ChangeEmail>) -> laravel::Result<Redirect> {
    check_current(&user, &input.current).await?;

    if !actions::account::change_email(&user, &input.email).await? {
        invalid!(email => "email_taken");
    }

    Ok(Redirect::back())
}
