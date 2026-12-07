use laravel::inertia;
use laravel::prelude::*;

use crate::actions;
use crate::models::{User, UserPolicy};

pub async fn store(user: Authenticated<User>, member: User) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::reset_password, &member).await?;

    let password = actions::users::reset_password(&user, &member).await?;

    inertia::flash("temporary_password", password)?;

    Ok(Redirect::back())
}
