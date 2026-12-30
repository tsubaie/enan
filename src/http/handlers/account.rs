use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;

use super::account_two_factor;
use crate::actions;
use crate::models::User;
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateAccount {
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(200))]
    pub name: String,
}

/// ACCT-B08: the member's own page. No route of the account takes a user id (ACCT-I01).
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    let current = request.session()?.id();
    let can_enroll_two_factor = account_two_factor::can_enroll().await?;

    Ok(inertia::render(
        "account/Index",
        props! {
            account => serde_json::json!({
                "revision": user.revision,
                "name": user.name,
                "email": user.email,
                "role": user.role,
            }),
            two_factor => serde_json::json!({
                "enabled": user.has_two_factor(),
                "can_enroll": can_enroll_two_factor,
            }),
            connector => actions::oauth::enabled().await?,
            person => actions::account::person(&user).await?,
            preferences => actions::account::preferences(&user).await?,
            sessions => actions::account::sessions(&user, &current).await?,
            phones => actions::mobile::phones(&user, None).await?,
            messages => Locale::of(&request).messages(&["common", "account", "admin", "auth", "mcp", "errors"]),
        },
    ))
}

pub async fn update(user: Authenticated<User>, Valid(input): Valid<UpdateAccount>) -> laravel::Result<Redirect> {
    if !actions::account::rename(&user, input.revision, &input.name).await? {
        invalid!(revision => "conflict");
    }

    Ok(Redirect::back())
}
