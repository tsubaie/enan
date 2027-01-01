use laravel::auth::Auth;
use laravel::db;
use laravel::hash::Password;
use laravel::http::NoContent;
use laravel::prelude::*;
use schemars::JsonSchema;
use serde::Serialize;

use super::account_passwords::{check_current, hold_current};
use crate::actions::account::{self, SessionRow};
use crate::actions::mobile::{self, Phone};
use crate::actions::users;
use crate::models::User;

#[derive(Serialize, JsonSchema)]
pub struct Devices {
    browsers: Vec<SessionRow>,
    phones: Vec<Phone>,
}

#[laravel::input]
#[derive(JsonSchema)]
#[validate(authenticated)]
pub struct SignOutElsewhere {
    #[validate(required)]
    #[schemars(with = "String")]
    current: Password,
}

/// MOBILE-B13: where the member is signed in, for the app.
pub async fn index(auth: Auth<User>, user: Authenticated<User>) -> laravel::Result<Json<Devices>> {
    let current = auth.token().await?.map(|token| token.id);

    Ok(Json(Devices {
        browsers: account::sessions(&user, "").await?,
        phones: mobile::phones(&user, current).await?,
    }))
}

/// MOBILE-B11: "Sign out everywhere else" from a phone. The framework's own needs a session, so the same
/// password is hashed again, which ends every browser, remembered ones too.
pub async fn destroy(
    auth: Auth<User>,
    user: Authenticated<User>,
    Valid(input): Valid<SignOutElsewhere>,
) -> laravel::Result<NoContent> {
    check_current(&user, &input.current).await?;

    db::transaction(async |_| {
        hold_current(&user).await?;
        let token = auth.token().await?.or_abort(401)?;
        auth.update_password(&input.current).await?;
        users::end_sessions(user.id).await?;
        mobile::end_others(&user, token.id).await
    })
    .await?;

    Ok(NoContent)
}
