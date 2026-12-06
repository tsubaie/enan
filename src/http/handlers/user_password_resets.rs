use laravel::inertia;
use laravel::prelude::*;

use crate::actions;
use crate::models::{User, UserPolicy};

pub async fn store(user: Authenticated<User>, member: User) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::update, &member).await?;

    // The changed hash signs its owner out before the page could show it: one's own password changes on the account page.
    if member.id == user.id {
        laravel::abort!(403);
    }

    let password = actions::users::reset_password(&user, &member).await?;

    inertia::flash("temporary_password", password)?;

    Ok(Redirect::back())
}
