use laravel::prelude::*;

use crate::actions;
use crate::actions::comments::NewComment;
use crate::models::{Comment, Task, TaskPolicy, User};

pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<NewComment>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::comment, &task).await?;

    actions::comments::add(&user, "task", task.id, input).await?;

    Ok(Redirect::back())
}

/// A comment reached through a task's address must be one of that task's, and the task must take comments.
pub async fn on_task(user: &Authenticated<User>, task: &Task, comment: &Comment) -> laravel::Result<()> {
    if comment.entity_type != "task" || comment.entity_id != task.id {
        laravel::abort!(404);
    }

    user.authorize(TaskPolicy::comment, task).await
}
