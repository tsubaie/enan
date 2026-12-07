use laravel::inertia;
use laravel::prelude::*;

use crate::actions;
use crate::actions::users::DirectoryLink;
use crate::http::handlers::users;
use crate::models::{AccessScope, Person, Role, User, UserPolicy};

#[laravel::input]
#[validate(authorize(UserPolicy::create))]
pub struct GrantAccess {
    #[transform(lowercase)]
    #[validate(required, email, max_length(320), unique(User::email).message("email_taken"))]
    pub email: String,
    #[serde(default)]
    pub role: Role,
    #[serde(default)]
    pub access_scope: AccessScope,
}

/// ADMIN-B06: grant workspace sign-in access to an existing live, unlinked person.
pub async fn store(
    user: Authenticated<User>,
    person: Person,
    Valid(input): Valid<GrantAccess>,
) -> laravel::Result<Redirect> {
    // `people.full_name` allows up to 500 characters; cap `users.name` at 200 to match `NewUser`.
    let name: String = person.name().chars().take(200).collect();
    let (_, password) = match actions::users::create(
        &user,
        &name,
        &input.email,
        input.role,
        input.access_scope,
        DirectoryLink::Link(person.id),
    )
    .await?
    {
        Ok(created) => created,
        Err(outcome) => return users::refused(Err(outcome)),
    };

    inertia::flash("temporary_password", password)?;

    Ok(Redirect::back())
}
