use laravel::prelude::*;

use super::tasks::answer;
use crate::actions;
use crate::actions::tasks::PromoteTask;
use crate::models::{Task, TaskPolicy, User};

/// TASKS-B08: "Make a task" on a subtask.
pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<PromoteTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(actions::tasks::promote(&user, &task, input.revision).await?)
}
