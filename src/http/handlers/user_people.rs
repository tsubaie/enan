use laravel::prelude::*;
use laravel::str::Uuid;

use super::users::refused;
use crate::actions;
use crate::models::{User, UserPolicy};

#[laravel::input]
#[validate(authenticated)]
pub struct LinkPerson {
    /// Empty to unlink.
    pub person_id: Option<Uuid>,
}

pub async fn update(
    user: Authenticated<User>,
    member: User,
    Valid(input): Valid<LinkPerson>,
) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::update, &member).await?;

    refused(actions::users::link_person(&user, &member, input.person_id).await?)
}
