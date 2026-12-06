use laravel::cookie::Cookie;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::models::User;
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authenticated)]
pub struct SetPreference {
    #[validate(required, max_length(64))]
    pub key: String,
    /// Empty for "use the workspace default" (ACCT-I03).
    pub value: Option<String>,
}

/// ACCT-B04: one preference of the member's own; an empty value hands it back to the workspace.
pub async fn update(user: Authenticated<User>, Valid(input): Valid<SetPreference>) -> laravel::Result<Redirect> {
    let value = input.value.as_deref().map(serde_json::Value::from);

    if let Err(reason) = actions::settings::set_preference(&user, &input.key, value.as_ref()).await? {
        invalid!(value => reason);
    }

    // The language a member reads in comes from the cookie, so it is set to what they now see.
    if input.key == "user.locale" {
        let now = actions::account::preference(&user, "user.locale").await?;

        if let Some(locale) = now.as_str().and_then(Locale::parse) {
            return Ok(Redirect::back().with_cookie(Cookie::new(Locale::COOKIE, locale.code()).forever()));
        }
    }

    Ok(Redirect::back())
}
