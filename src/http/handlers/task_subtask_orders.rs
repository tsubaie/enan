use laravel::prelude::*;

use super::tasks::answer;
use crate::models::{Task, TaskPolicy, User};
use crate::services::tasks::{OrderSubtasks, TaskService};

/// TASKS-I05: the whole checklist's order, saved as one write.
pub async fn update(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    task: Task,
    Valid(input): Valid<OrderSubtasks>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(tasks.reorder(&user, &task, &input.ids).await?)
}
