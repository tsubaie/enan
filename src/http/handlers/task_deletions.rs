use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::actions::tasks::DeleteTasks;
use crate::models::{TaskPolicy, User};

/// EP-B21: the bulk bar's "Move to trash": one operation over the selected tasks.
pub async fn store(user: Authenticated<User>, Valid(input): Valid<DeleteTasks>) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::delete_any, ()).await?;

    actions::tasks::delete_many(&user, input).await?;

    Ok(Redirect::back())
}

/// EP-B36b: Undo of that operation, named by the id the reader gave it.
pub async fn destroy(user: Authenticated<User>, Params(op): Params<Uuid>) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::delete_any, ()).await?;

    actions::tasks::restore_operation(&user, op).await?;

    Ok(Redirect::back())
}
