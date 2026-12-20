use laravel::prelude::*;
use laravel::str::Uuid;

use super::users::refused;
use crate::actions;
use crate::models::{User, UserPolicy};

#[laravel::input]
#[validate(authorize(UserPolicy::update, route))]
pub struct LinkPerson {
    /// Empty to unlink.
    pub person_id: Option<Uuid>,
}

pub async fn update(
    user: Authenticated<User>,
    member: User,
    Valid(input): Valid<LinkPerson>,
) -> laravel::Result<Redirect> {
    refused(actions::users::link_person(&user, &member, input.person_id).await?)
}
