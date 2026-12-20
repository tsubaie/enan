use laravel::prelude::*;
use laravel::str::Uuid;

use super::people::saved;
use crate::actions;
use crate::models::{Person, PersonPolicy, User};

#[laravel::input]
#[validate(authorize(PersonPolicy::restore, route))]
pub struct RestorePerson {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub op: Uuid,
}

pub async fn store(
    user: Authenticated<User>,
    person: Person,
    Valid(input): Valid<RestorePerson>,
) -> laravel::Result<Redirect> {
    saved(actions::people::restore(&user, &person, input.revision, input.op).await?)
}
