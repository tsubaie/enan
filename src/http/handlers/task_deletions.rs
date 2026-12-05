use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::actions::tasks::DeleteTasks;
use crate::models::{TaskPolicy, User};

pub async fn store(user: Authenticated<User>, Valid(input): Valid<DeleteTasks>) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::delete_any, ()).await?;

    actions::tasks::delete_many(&user, input).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, Params(op): Params<Uuid>) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::delete_any, ()).await?;

    actions::tasks::restore_operation(&user, op).await?;

    Ok(Redirect::back())
}
