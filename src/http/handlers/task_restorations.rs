use laravel::prelude::*;

use super::tasks::answer;
use crate::actions;
use crate::actions::tasks::RestoreTask;
use crate::models::{Task, TaskPolicy, User};

pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<RestoreTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::restore, &task).await?;

    answer(actions::tasks::restore(&user, &task, input).await?)
}
