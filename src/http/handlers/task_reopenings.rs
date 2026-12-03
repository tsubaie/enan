use laravel::prelude::*;

use super::tasks::answer;
use crate::models::{Task, TaskPolicy, User};
use crate::services::tasks::{ReopenTask, TaskService};

/// TASKS-B02b: a completed task becomes a next action again. It is not an undo.
pub async fn store(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    task: Task,
    Valid(input): Valid<ReopenTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(tasks.reopen(&user, &task, input.revision).await?)
}
