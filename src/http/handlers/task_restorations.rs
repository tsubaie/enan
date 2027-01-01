use laravel::prelude::*;
use laravel::str::Uuid;
use schemars::JsonSchema;

use super::tasks::answer;
use crate::actions;
use crate::models::{Task, TaskPolicy, User};

#[laravel::input]
#[derive(JsonSchema)]
#[validate(authorize(TaskPolicy::view, route))]
pub struct RestoreTask {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub op: Uuid,
}

pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<RestoreTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::restore, &task).await?;

    answer(actions::tasks::restore(&user, &task, input.revision, input.op).await?)
}
