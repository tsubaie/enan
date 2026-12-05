use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use super::tasks::answer;
use crate::actions;
use crate::actions::tasks::{CompleteTask, Completion, UndoCompletion};
use crate::models::{Task, TaskPolicy, User};

pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<CompleteTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    match actions::tasks::complete(&user, &task, input).await? {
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
    user.authorize(TaskPolicy::update, &task).await?;

    answer(actions::tasks::undo_completion(&user, &task, input.op).await?)
}
