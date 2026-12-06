use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::models::{PersonPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct DeletePeople {
    #[validate(required)]
    pub op: Uuid,
    #[validate(required, min_items(1), max_items(200))]
    pub ids: Vec<Uuid>,
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<DeletePeople>) -> laravel::Result<Redirect> {
    user.authorize(PersonPolicy::delete_any, ()).await?;

    actions::people::delete_many(&user, input.op, &input.ids).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, Params(op): Params<Uuid>) -> laravel::Result<Redirect> {
    user.authorize(PersonPolicy::delete_any, ()).await?;

    actions::people::restore_operation(&user, op).await?;

    Ok(Redirect::back())
}
