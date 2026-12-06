use laravel::prelude::*;

use super::users::refused;
use crate::actions;
use crate::actions::users::LinkPerson;
use crate::models::{User, UserPolicy};

pub async fn update(
    user: Authenticated<User>,
    member: User,
    Valid(input): Valid<LinkPerson>,
) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::update, &member).await?;

    refused(actions::users::link_person(&user, &member, input).await?)
}
