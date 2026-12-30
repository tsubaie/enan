use laravel::http::NoContent;
use laravel::prelude::*;

use crate::actions::mobile;
use crate::models::User;

/// MOBILE-B13: signs one of the member's phones out from the app.
pub async fn destroy(user: Authenticated<User>, Params(phone): Params<i64>) -> laravel::Result<NoContent> {
    laravel::abort_unless(mobile::end(&user, phone).await?, 404)?;

    Ok(NoContent)
}
