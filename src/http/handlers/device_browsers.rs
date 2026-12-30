use laravel::http::NoContent;
use laravel::prelude::*;

use crate::actions::account;
use crate::models::User;

/// MOBILE-B13: signs one of the member's browsers out from the app.
pub async fn destroy(user: Authenticated<User>, Params(session): Params<String>) -> laravel::Result<NoContent> {
    laravel::abort_unless(account::end_session(&user, &session, "").await?, 404)?;

    Ok(NoContent)
}
