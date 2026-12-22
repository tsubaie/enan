use laravel::prelude::*;

use crate::actions;
use crate::actions::tasks::AtRevision;
use crate::models::{Task, User};

pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<AtRevision>,
) -> laravel::Result<Redirect> {
    actions::tasks::reopen_for(&user, &task, input.revision).await?;

    Ok(Redirect::back())
}
