use laravel::prelude::*;
use laravel::str::Uuid;

use super::tasks::answer;
use crate::actions;
use crate::models::{Task, TaskPolicy, User};

#[laravel::input]
#[validate(authorize(TaskPolicy::view, route("task")))]
pub struct OrderSubtasks {
    #[validate(required, min_items(1), max_items(200))]
    pub ids: Vec<Uuid>,
}

pub async fn update(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<OrderSubtasks>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::work, &task).await?;

    answer(actions::tasks::reorder(&user, &task, &input.ids).await?)
}
