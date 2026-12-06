use laravel::prelude::*;

use super::tasks::answer;
use crate::actions;
use crate::models::{Task, TaskPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct ReopenTask {
    #[validate(required)]
    pub revision: i64,
}

pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<ReopenTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(actions::tasks::reopen(&user, &task, input.revision).await?)
}
