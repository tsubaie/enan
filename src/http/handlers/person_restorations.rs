use laravel::prelude::*;

use super::people::{DeletePerson, saved};
use crate::actions;
use crate::models::{Person, PersonPolicy, User};

pub async fn store(
    user: Authenticated<User>,
    person: Person,
    Valid(input): Valid<DeletePerson>,
) -> laravel::Result<Redirect> {
    user.authorize(PersonPolicy::restore, &person).await?;

    saved(actions::people::restore(&user, &person, input.revision, input.op).await?)
}
