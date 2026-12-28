use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{InvalidInput, ValidRequest, invalid};

use crate::actions::{setup, sign_in_methods};
use crate::http::handlers::{home, two_factor_challenges, workspace_setup};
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

fn rate_limited() -> laravel::Error {
    laravel::Error::new(429, InvalidInput::new().with("email", "rate_limited"))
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
    let email_limit = Limit::per(20, 15.minutes());
    let email_key = format!("login-email:{}", login.email);

    // Reject immediately when the cross-network budget is already exhausted, without running bcrypt.
    if rate_limit::check(&email_key, email_limit).await?.is_err() {
        return Err(rate_limited());
    }

    // ADMIN-B64: a disabled password method answers like a wrong password without validating credentials.
    if !sign_in_methods::is_enabled("password").await? {
        if rate_limit::attempt(&email_key, email_limit).await?.is_err() {
            return Err(rate_limited());
        }
        sign_in_methods::record_failure(&login.email, "password").await?;
        invalid!(email => "credentials_wrong");
    }

    let validated = match auth.validate(&login.email, &login.password).await {
        Ok(user) => user,
        // Attempts already blocked by the 5/min per-network limit do not burn the 15-minute cross-network budget.
        Err(error) if error.status() == 429 && error.is::<InvalidInput>() => return Err(rate_limited()),
        Err(error) => return Err(error),
    };

    if rate_limit::attempt(&email_key, email_limit).await?.is_err() {
        return Err(rate_limited());
    }

    // ADMIN-B03: a deactivated member answers like a wrong password and keeps the cross-network counter.
    let Some(user) = validated.filter(|user| user.is_active) else {
        sign_in_methods::record_failure(&login.email, "password").await?;
        invalid!(email => "credentials_wrong");
    };

    rate_limit::clear(&email_key).await?;
    two_factor_challenges::complete_or_challenge(&auth, login.request(), &user, "password").await?;

    Ok(Redirect::intended(home::show, ()))
}

pub async fn destroy(auth: Auth<User>, inertia: Inertia) -> laravel::Result<Response> {
    auth.logout_current_device().await?;

    inertia.clear_history();

    Ok(inertia::location(route!(create)?).into_response())
}
