use laravel::prelude::*;

use super::tasks::answer;
use crate::models::{Task, TaskPolicy, User};
use crate::services::tasks::{RestoreTask, TaskService};

/// EP-B36b: Undo, and Restore from the trash.
pub async fn store(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    task: Task,
    Valid(input): Valid<RestoreTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::restore, &task).await?;

    answer(tasks.restore(&user, &task, input).await?)
}
