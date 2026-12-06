use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::models::{TaskPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteTasks {
    #[validate(required)]
    pub op: Uuid,
    #[validate(max_length(1000))]
    pub reason: Option<String>,
    #[validate(required, min_items(1), max_items(200))]
    pub ids: Vec<Uuid>,
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<DeleteTasks>) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::delete_any, ()).await?;

    actions::tasks::delete_many(&user, input.op, &input.ids, input.reason).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, Params(op): Params<Uuid>) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::delete_any, ()).await?;

    actions::tasks::restore_operation(&user, op).await?;

    Ok(Redirect::back())
}
