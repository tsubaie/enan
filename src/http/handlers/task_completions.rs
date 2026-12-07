use laravel::inertia;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use super::tasks::answer;
use crate::actions;
use crate::actions::tasks::Completion;
use crate::models::{Task, TaskPolicy, User};

#[laravel::input]
#[validate(authorize(TaskPolicy::view, route("task")))]
pub struct CompleteTask {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub op: Uuid,
    #[serde(default)]
    pub force: bool,
}

#[laravel::input]
#[validate(authorize(TaskPolicy::view, route("task")))]
pub struct UndoCompletion {
    #[validate(required)]
    pub op: Uuid,
}

pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<CompleteTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::work, &task).await?;

    match actions::tasks::complete(&user, &task, input.revision, input.op, input.force).await? {
        Completion::Done => Ok(Redirect::back()),
        Completion::Stale => invalid!(revision => "conflict"),
        Completion::OpenSubtasks(open) => {
            inertia::flash("open_subtasks", open)?;

            invalid!(subtasks => "rule_violation")
        }
    }
}

pub async fn destroy(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<UndoCompletion>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::work, &task).await?;

    answer(actions::tasks::undo_completion(&user, &task, input.op).await?)
}
