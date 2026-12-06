use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::model::update;
use laravel::prelude::*;

use crate::actions::sign_in_methods;
use crate::http::handlers::{home, sessions};
use crate::models::User;

/// ADMIN-B65: leaves for Google's sign-in page, while Google is one of the workspace's ways in.
pub async fn create() -> laravel::Result<Redirect> {
    if !sign_in_methods::is_enabled("google").await? {
        laravel::abort!(404);
    }

    social::redirect(Provider::GOOGLE)
}

/// ADMIN-B65: Google signs in an existing, active member only; it never makes an account.
pub async fn show(auth: Auth<User>) -> laravel::Result<Redirect> {
    if !sign_in_methods::is_enabled("google").await? {
        laravel::abort!(404);
    }

    let profile = match social::user(Provider::GOOGLE).await {
        Ok(profile) => profile,
        Err(social::Error::Denied) => return Ok(redirect!(sessions::create)),
        Err(error) => return Err(error.into()),
    };

    let linked = User::first_where(User::google_id.eq(&profile.id)).await?;
    let user = match (linked, profile.verified_email()) {
        (Some(user), _) => Some(user),
        // The first time, the member is found by the address Google verified, and linked.
        (None, Some(email)) => match User::first_where(User::email.eq(email.to_lowercase())).await? {
            Some(mut user) => {
                update!(user { google_id: &profile.id }).await?;

                Some(user)
            }
            None => None,
        },
        (None, None) => None,
    };

    let Some(user) = user.filter(|user| user.is_active) else {
        let tried = profile.verified_email().unwrap_or_default();

        sign_in_methods::record_failure(tried, "google").await?;

        return Ok(redirect!(sessions::create).with("status", "google-no-account"));
    };

    sign_in_methods::record(&user, "google").await?;
    auth.login(&user).await?;

    Ok(Redirect::intended(home::show, ()))
}
