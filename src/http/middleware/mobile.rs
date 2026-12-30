use laravel::auth::Auth;
use laravel::context;
use laravel::http::{Next, Request, Response, middleware};

use crate::actions::{audit, mobile};
use crate::http::handlers::app_authorizations;
use crate::models::User;

/// MOBILE-B12: what a phone changes is named in the audit log as coming from the app.
#[middleware]
pub async fn name_mobile_app(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if auth.token().await?.is_some() {
        context::add_hidden(audit::VIA, mobile::APP.to_owned());
    }

    Ok(next.run(request).await)
}

/// MOBILE-B10: a guest who arrives here signs in only for the app, so that sign-in ends with it.
#[middleware]
pub async fn note_app_sign_in(auth: Auth<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if auth.user().await?.is_none() {
        app_authorizations::note_started(&request)?;
    }

    Ok(next.run(request).await)
}
