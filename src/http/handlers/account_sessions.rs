use laravel::prelude::*;

use crate::actions;
use crate::models::User;

/// ACCT-B03: ends one other session of the member's own.
pub async fn destroy(
    user: Authenticated<User>,
    Params(session): Params<String>,
    request: Request,
) -> laravel::Result<Redirect> {
    if !actions::account::end_session(&user, &session, &request.session()?.id()).await? {
        laravel::abort!(404);
    }

    Ok(Redirect::back())
}
