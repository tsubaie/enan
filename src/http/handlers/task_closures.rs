use laravel::prelude::*;

use super::tasks::answer;
use crate::actions;
use crate::models::{Task, TaskPolicy, User};

#[laravel::input]
#[validate(authorize(TaskPolicy::view, route))]
pub struct CloseTask {
    #[validate(required)]
    pub revision: i64,
}

pub async fn store(user: Authenticated<User>, task: Task, Valid(input): Valid<CloseTask>) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(actions::tasks::close(&user, &task, input.revision).await?)
}

pub async fn destroy(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<CloseTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(actions::tasks::reopen_closed(&user, &task, input.revision).await?)
}
