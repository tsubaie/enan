use laravel::prelude::*;
use laravel::time::civil::Date;
use laravel::validation::invalid;

use super::tasks::answer;
use crate::actions;
use crate::actions::tasks::Write;
use crate::models::{Task, TaskPolicy, User};

#[laravel::input]
#[validate(authorize(TaskPolicy::view, route))]
pub struct SnoozeTask {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub until: Date,
}

#[laravel::input]
#[validate(authorize(TaskPolicy::view, route))]
pub struct UnsnoozeTask {
    #[validate(required)]
    pub revision: i64,
}

pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<SnoozeTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    match actions::tasks::snooze(&user, &task, input.revision, input.until).await? {
        Write::Refused => invalid!(until => "rule_violation"),
        outcome => answer(outcome),
    }
}

pub async fn destroy(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<UnsnoozeTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(actions::tasks::unsnooze(&user, &task, input.revision).await?)
}
