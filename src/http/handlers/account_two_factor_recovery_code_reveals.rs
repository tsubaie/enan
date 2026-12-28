use laravel::prelude::*;

use super::account_two_factor::REVEAL_CODES_FLASH;
use crate::models::User;

/// Flashes a one-render reveal flag for backup recovery codes so `?reveal=1` never enters URLs or history.
pub async fn store(user: Authenticated<User>, request: Request) -> laravel::Result<Redirect> {
    if !user.has_two_factor() {
        laravel::abort!(404);
    }

    request.session()?.flash(REVEAL_CODES_FLASH, true);

    Ok(Redirect::back())
}
