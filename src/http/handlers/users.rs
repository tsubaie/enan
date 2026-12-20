use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde::{Deserialize, Serialize};

use crate::actions;
use crate::actions::users::{DirectoryLink, Refused};
use crate::models::{AccessScope, Role, User, UserPolicy};
use crate::support::locale::Locale;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DirectoryChoice {
    #[default]
    Create,
    Link,
    None,
}

#[laravel::input]
#[validate(authorize(UserPolicy::create))]
pub struct NewUser {
    #[validate(required, max_length(200))]
    pub name: String,
    // An address another account holds, in any case, is refused on its field.
    #[transform(lowercase)]
    #[validate(required, email, max_length(320), unique(User::email).message("email_taken"))]
    pub email: String,
    #[serde(default)]
    pub role: Role,
    #[serde(default)]
    pub access_scope: AccessScope,
    #[serde(default)]
    pub directory: DirectoryChoice,
    #[validate(required_if(directory, DirectoryChoice::Link).message("person_taken"))]
    pub person_id: Option<Uuid>,
}

#[laravel::input]
#[validate(authorize(UserPolicy::update, route))]
pub struct EditUser {
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(200))]
    pub name: String,
    pub role: Role,
    #[serde(default)]
    pub access_scope: AccessScope,
    pub is_active: bool,
}

pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(UserPolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/Users",
        props! {
            members => actions::users::list().await?,
            people => inertia::defer(actions::users::linkable_people),
            messages => Locale::of(&request).messages(&["common", "admin", "account", "auth", "errors"]),
        },
    ))
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewUser>) -> laravel::Result<Redirect> {
    let directory = match (input.directory, input.person_id) {
        (DirectoryChoice::Create, _) => DirectoryLink::Create,
        (DirectoryChoice::Link, Some(person_id)) => DirectoryLink::Link(person_id),
        (DirectoryChoice::Link, None) => invalid!(person_id => "person_taken"),
        (DirectoryChoice::None, _) => DirectoryLink::None,
    };

    let (_, password) = match actions::users::create(
        &user,
        &input.name,
        &input.email,
        input.role,
        input.access_scope,
        directory,
    )
    .await?
    {
        Ok(created) => created,
        Err(outcome) => return refused(Err(outcome)),
    };

    // ADMIN-B03: the temporary password is shown once, and is never stored where a page could read it again.
    inertia::flash("temporary_password", password)?;

    Ok(Redirect::back())
}

pub async fn update(
    user: Authenticated<User>,
    member: User,
    Valid(input): Valid<EditUser>,
) -> laravel::Result<Redirect> {
    refused(
        actions::users::update(
            &user,
            &member,
            input.revision,
            &input.name,
            input.role,
            input.access_scope,
            input.is_active,
        )
        .await?,
    )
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
