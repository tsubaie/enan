use laravel::prelude::*;

use super::tasks::answer;
use crate::actions;
use crate::actions::tasks::ReopenTask;
use crate::models::{Task, TaskPolicy, User};

/// TASKS-B02b: a completed task becomes a next action again. It is not an undo.
pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<ReopenTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(actions::tasks::reopen(&user, &task, input.revision).await?)
}
