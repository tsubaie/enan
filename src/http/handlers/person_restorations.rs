use laravel::prelude::*;

use super::people::saved;
use crate::actions;
use crate::actions::people::DeletePerson;
use crate::models::{Person, PersonPolicy, User};

pub async fn store(
    user: Authenticated<User>,
    person: Person,
    Valid(input): Valid<DeletePerson>,
) -> laravel::Result<Redirect> {
    user.authorize(PersonPolicy::restore, &person).await?;

    saved(actions::people::restore(&user, &person, input).await?)
}
