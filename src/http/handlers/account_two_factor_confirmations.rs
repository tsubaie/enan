use laravel::auth::TwoFactor;
use laravel::hash::Password;
use laravel::inertia::Inertia;
use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidRequest, invalid};
use serde_json::json;

use super::account_two_factor::{REVEAL_CODES_FLASH, can_enroll};
use crate::actions::audit;
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmTwoFactor {
    #[validate(required)]
    code: Password,
}

pub async fn store(
    user: Authenticated<User>,
    two_factor: TwoFactor<User>,
    inertia: Inertia,
    input: ValidRequest<ConfirmTwoFactor>,
) -> laravel::Result<Redirect> {
    if !can_enroll().await? {
        laravel::abort!(404);
    }

    match two_factor.confirm(&input.code).await {
        Ok(()) => {}
        Err(error) if error.status() == 429 && error.is::<InvalidInput>() => {
            return Err(laravel::Error::new(
                429,
                InvalidInput::new().with("code", "rate_limited"),
            ));
        }
        Err(error) if error.is::<InvalidInput>() => invalid!(code => "code_wrong"),
        Err(error) => return Err(error),
    }

    audit::record_change(Some(&user), "user.two_factor_enabled", user.id, json!({})).await?;
    input.request().session()?.flash(REVEAL_CODES_FLASH, true);
    inertia.clear_history();

    Ok(Redirect::back())
}
