use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, props};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions::setup::{self, Setup};
use crate::actions::sign_in_methods;
use crate::http::handlers::{home, sessions};
use crate::models::User;
use crate::support::locale::{Locale, sign_in_messages};

#[laravel::input]
#[validate(anyone)]
pub struct SetupForm {
    #[validate(required, max_length(128))]
    pub setup_token: String,
    #[validate(required, max_length(200))]
    pub name: String,
    #[validate(required, max_length(200))]
    pub workspace_name: String,
    #[validate(required, max_length(64), timezone.message("timezone_invalid"))]
    pub timezone: String,
    pub locale: Locale,
    #[validate(max_length(200))]
    pub principal_name: Option<String>,
    #[transform(lowercase)]
    #[validate(required, email, max_length(320))]
    pub email: String,
    #[validate(required, min_length(12), max_length(256))]
    pub password: Password,
}

/// ADMIN-B01: the setup page exists only until the workspace has its first administrator.
pub async fn create(request: Request) -> laravel::Result<Response> {
    if setup::is_complete().await? {
        return Ok(redirect!(sessions::create).into_response());
    }

    setup::announce_token().await?;

    Ok(inertia::render("auth/Setup", props! { messages => sign_in_messages(&request) }).into_response())
}

pub async fn store(auth: Auth<User>, Valid(input): Valid<SetupForm>) -> laravel::Result<Redirect> {
    let data = Setup {
        setup_token: input.setup_token,
        name: input.name,
        workspace_name: input.workspace_name,
        timezone: input.timezone,
        locale: input.locale,
        principal_name: input.principal_name,
        email: input.email,
        password: input.password,
    };
    let user = match setup::complete(&data).await? {
        Ok(user) => user,
        Err("timezone_invalid") => invalid!(timezone => "timezone_invalid"),
        Err(reason) => invalid!(setup_token => reason),
    };

    sign_in_methods::record(&user, "password").await?;
    auth.login(&user).await?;

    Ok(redirect!(home::show))
}
