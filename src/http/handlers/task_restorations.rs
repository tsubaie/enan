use laravel::prelude::*;

use super::tasks::answer;
use crate::actions;
use crate::actions::tasks::RestoreTask;
use crate::models::{Task, TaskPolicy, User};

/// EP-B36b: Undo, and Restore from the trash.
pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<RestoreTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::restore, &task).await?;

    answer(actions::tasks::restore(&user, &task, input).await?)
}
