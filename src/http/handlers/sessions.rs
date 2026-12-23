use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};

use crate::actions::{setup, sign_in_methods};
use crate::http::handlers::{home, workspace_setup};
use crate::models::User;
use crate::support::locale::sign_in_messages;

#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
}

#[laravel::auth::page(login)]
pub async fn create(request: Request) -> laravel::Result<Response> {
    // ADMIN-B01: a workspace nobody has set up yet has no one to sign in.
    if !setup::is_complete().await? {
        return Ok(redirect!(workspace_setup::create).into_response());
    }

    Ok(inertia::render(
        "auth/Login",
        props! {
            // ADMIN-B64: the page offers exactly the ways in that are on.
            methods => sign_in_methods::status().await?.enabled,
            // ADMIN-B02: the link to recovery shows only while the operator offers it.
            recovery => crate::actions::recovery::is_offered(),
            messages => sign_in_messages(&request),
        },
    )
    .into_response())
}

pub async fn store(auth: Auth<User>, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    let limit = Limit::per_minute(5);
    let email_limit = Limit::per(20, 15.minutes());
    let key = format!("login:{}|{}", login.email, login.request().ip_network());
    let email_key = format!("login-email:{}", login.email);

    // Counted before checking, so guesses sent all at once stay within the limit...
    if rate_limit::attempt(&key, limit).await?.is_err() || rate_limit::attempt(&email_key, email_limit).await?.is_err()
    {
        invalid!(email => "rate_limited");
    }

    // ADMIN-B64: a way in that is switched off answers like a wrong password. ADMIN-B03: so does
    // a deactivated member.
    let user = match auth.validate(&login.email, &login.password).await? {
        Some(user) if user.is_active && sign_in_methods::is_enabled("password").await? => user,
        _ => {
            sign_in_methods::record_failure(&login.email, "password").await?;
            invalid!(email => "credentials_wrong");
        }
    };

    sign_in_methods::record(&user, "password").await?;

    rate_limit::clear(&key).await?;
    rate_limit::clear(&email_key).await?;
    auth.login(&user).await?;

    Ok(Redirect::intended(home::show, ()))
}

pub async fn destroy(auth: Auth<User>, inertia: Inertia) -> laravel::Result<Response> {
    auth.logout_current_device().await?;

    inertia.clear_history();

    Ok(inertia::location(route!(create)?).into_response())
}
