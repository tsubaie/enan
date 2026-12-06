use laravel::auth::Auth;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::setup::{self, Setup};
use crate::actions::sign_in_methods;
use crate::http::handlers::{home, sessions};
use crate::models::User;
use crate::support::locale::sign_in_messages;

/// ADMIN-B01: the setup page exists only until the workspace has its first administrator.
pub async fn create(request: Request) -> laravel::Result<Response> {
    if setup::is_complete().await? {
        return Ok(redirect!(sessions::create).into_response());
    }

    setup::announce_token().await?;

    Ok(inertia::render("auth/Setup", props! { messages => sign_in_messages(&request) }).into_response())
}

pub async fn store(auth: Auth<User>, Valid(input): Valid<Setup>) -> laravel::Result<Redirect> {
    let user = match setup::complete(&input).await? {
        Ok(user) => user,
        Err("timezone_invalid") => invalid!(timezone => "timezone_invalid"),
        Err(reason) => invalid!(setup_token => reason),
    };

    sign_in_methods::record(&user, "password").await?;
    auth.login(&user).await?;

    Ok(redirect!(home::show))
}
