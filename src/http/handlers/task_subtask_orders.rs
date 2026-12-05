use laravel::prelude::*;

use super::tasks::answer;
use crate::actions;
use crate::actions::tasks::OrderSubtasks;
use crate::models::{Task, TaskPolicy, User};

pub async fn update(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<OrderSubtasks>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(actions::tasks::reorder(&user, &task, &input.ids).await?)
}
