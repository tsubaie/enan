use laravel::auth::Auth;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::prelude::*;

use crate::models::User;
use crate::support::locale::Locale;

#[laravel::auth::page(login)]
pub async fn create(request: Request) -> Page {
    inertia::render(
        "auth/Login",
        props! { messages => Locale::of(&request).messages(&["common", "auth", "errors"]) },
    )
}

pub async fn destroy(auth: Auth<User>, inertia: Inertia) -> laravel::Result<Redirect> {
    auth.logout().await?;

    inertia.clear_history();

    Ok(Redirect::to("/login"))
}
