use laravel::prelude::*;
use schemars::JsonSchema;

use super::tasks::answer;
use crate::actions;
use crate::models::{Task, TaskPolicy, User};

#[laravel::input]
#[derive(JsonSchema)]
#[validate(authorize(TaskPolicy::view, route))]
pub struct PromoteTask {
    #[validate(required)]
    pub revision: i64,
}

pub async fn store(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<PromoteTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(actions::tasks::promote(&user, &task, input.revision).await?)
}
