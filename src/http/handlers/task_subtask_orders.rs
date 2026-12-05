use laravel::prelude::*;

use super::tasks::answer;
use crate::actions;
use crate::actions::tasks::OrderSubtasks;
use crate::models::{Task, TaskPolicy, User};

/// TASKS-I05: the whole checklist's order, saved as one write.
pub async fn update(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<OrderSubtasks>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(actions::tasks::reorder(&user, &task, &input.ids).await?)
}
