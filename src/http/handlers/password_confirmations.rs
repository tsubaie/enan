use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::{InvalidInput, invalid};

use super::account;
use super::account_passwords::{clear_current_attempts, record_wrong_current, take_current_attempt};
use crate::models::User;
use crate::support::locale::sign_in_messages;

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmPassword {
    #[validate(required)]
    password: Password,
}

#[laravel::auth::page(confirm_password)]
pub async fn create(request: Request) -> laravel::Result<Page> {
    Ok(inertia::render(
        "auth/ConfirmPassword",
        props! {
            messages => sign_in_messages(&request),
        },
    ))
}

pub async fn store(
    auth: Auth<User>,
    user: Authenticated<User>,
    Valid(input): Valid<ConfirmPassword>,
) -> laravel::Result<Redirect> {
    take_current_attempt(&user, "password").await?;

    match auth.confirm_password(&input.password).await {
        Ok(()) => {}
        Err(error) if error.is::<InvalidInput>() => {
            record_wrong_current(&user).await?;
            invalid!(password => "current_wrong");
        }
        Err(error) => return Err(error),
    }

    clear_current_attempts(&user).await?;

    Ok(Redirect::intended(account::show, ()))
}
