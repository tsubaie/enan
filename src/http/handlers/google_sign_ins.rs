use laravel::auth::Auth;
use laravel::auth::social::{self, Provider};
use laravel::inertia;
use laravel::prelude::*;

use crate::actions::sign_in_methods;
use crate::http::handlers::{home, sessions, two_factor_challenges};
use crate::models::User;

/// ADMIN-B65: leaves for Google's sign-in page, while Google is one of the workspace's ways in.
pub async fn create() -> laravel::Result<Redirect> {
    let Some(credentials) = sign_in_methods::active_google_credentials().await? else {
        laravel::abort!(404);
    };

    social::provider(Provider::GOOGLE).client(credentials).redirect()
}

/// ADMIN-B65: Google signs in an existing, active member only; it never makes an account.
pub async fn show(auth: Auth<User>, request: Request) -> laravel::Result<Redirect> {
    let Some(credentials) = sign_in_methods::active_google_credentials().await? else {
        laravel::abort!(404);
    };

    let profile = match social::provider(Provider::GOOGLE).client(credentials).user().await {
        Ok(profile) => profile,
        Err(social::Error::Denied) => return Ok(redirect!(sessions::create)),
        Err(error) => return Err(error.into()),
    };

    let Some(user) = sign_in_methods::resolve_google_user(&profile.id, profile.verified_email()).await? else {
        let tried = profile.verified_email().unwrap_or_default();

        sign_in_methods::record_failure(tried, "google").await?;
        inertia::flash("status", "google-no-account")?;

        return Ok(redirect!(sessions::create));
    };

    two_factor_challenges::complete_or_challenge(&auth, &request, &user, "google").await?;

    Ok(Redirect::intended(home::show, ()))
}
