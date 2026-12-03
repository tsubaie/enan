use laravel::prelude::*;
use laravel::validation::invalid;

use super::tasks::answer;
use crate::models::{Task, TaskPolicy, User};
use crate::services::tasks::{CompleteTask, Completion, TaskService, UndoCompletion};

/// TASKS-B02a: completing is its own action, with the open subtasks when the reader says so.
pub async fn store(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    task: Task,
    Valid(input): Valid<CompleteTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    match tasks.complete(&user, &task, input).await? {
        Completion::Done => Ok(Redirect::back()),
        Completion::Stale => invalid!(revision => "conflict"),
        // The page asks whether they go too, and says how many there are.
        Completion::OpenSubtasks(open) => invalid!(open_subtasks => open.to_string()),
    }
}

/// TASKS-B02b: Undo of one completion, named by the id the reader gave it.
pub async fn destroy(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    task: Task,
    Valid(input): Valid<UndoCompletion>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(tasks.undo_completion(&user, &task, input.op).await?)
}
