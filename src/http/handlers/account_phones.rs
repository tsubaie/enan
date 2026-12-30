use laravel::prelude::*;

use crate::actions::mobile;
use crate::models::User;

/// MOBILE-B13: signs one of the member's phones out from their account page.
pub async fn destroy(user: Authenticated<User>, Params(phone): Params<i64>) -> laravel::Result<Redirect> {
    laravel::abort_unless(mobile::end(&user, phone).await?, 404)?;

    Ok(Redirect::back())
}
