use laravel::prelude::*;

use super::tasks::answer;
use crate::models::{Task, TaskPolicy, User};
use crate::services::tasks::{PromoteTask, TaskService};

/// TASKS-B08: "Make a task" on a subtask.
pub async fn store(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    task: Task,
    Valid(input): Valid<PromoteTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(tasks.promote(&user, &task, input.revision).await?)
}
