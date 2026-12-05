use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::account::UpdateAccount;
use crate::models::User;
use crate::support::locale::Locale;

/// ACCT-B08: the member's own page. No route of the account takes a user id (ACCT-I01).
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    let current = request.session()?.id();

    Ok(inertia::render(
        "account/Index",
        props! {
            account => serde_json::json!({
                "revision": user.revision,
                "name": user.name,
                "email": user.email,
                "role": user.role,
                "password_changed_at": user.password_changed_at,
            }),
            person => actions::account::person(&user).await?,
            preferences => actions::account::preferences(&user).await?,
            sessions => actions::account::sessions(&user, &current).await?,
            methods => actions::sign_in_methods::status().await?.enabled,
            messages => Locale::of(&request).messages(&["common", "account", "admin", "auth", "errors"]),
        },
    ))
}

pub async fn update(user: Authenticated<User>, Valid(input): Valid<UpdateAccount>) -> laravel::Result<Redirect> {
    if !actions::account::rename(&user, &input).await? {
        invalid!(revision => "conflict");
    }

    Ok(Redirect::back())
}
