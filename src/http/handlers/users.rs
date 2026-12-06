use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::users::{EditUser, NewUser, Refused};
use crate::models::{User, UserPolicy};
use crate::support::locale::Locale;

pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(UserPolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/Users",
        props! {
            members => actions::users::list().await?,
            people => inertia::defer(actions::people::directory),
            messages => Locale::of(&request).messages(&["common", "admin", "account", "auth", "errors"]),
        },
    ))
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewUser>) -> laravel::Result<Redirect> {
    let (_, password) = actions::users::create(&user, input).await?;

    // ADMIN-B03: the temporary password is shown once, and is never stored where a page could read it again.
    inertia::flash("temporary_password", password)?;

    Ok(Redirect::back())
}

pub async fn update(
    user: Authenticated<User>,
    member: User,
    Valid(input): Valid<EditUser>,
) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::update, &member).await?;

    refused(actions::users::update(&user, &member, input).await?)
}

pub fn refused(outcome: Result<(), Refused>) -> laravel::Result<Redirect> {
    match outcome {
        Ok(()) => Ok(Redirect::back()),
        Err(Refused::Conflict) => invalid!(revision => "conflict"),
        Err(Refused::LastAdmin) => invalid!(role => "last_admin"),
        Err(Refused::PersonTaken) => invalid!(person_id => "person_taken"),
        Err(Refused::OwnAccount) => invalid!(is_active => "own_account"),
    }
}
