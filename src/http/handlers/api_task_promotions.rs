use laravel::prelude::*;

use super::api_tasks::record;
use super::task_promotions::PromoteTask;
use crate::actions::tasks::TaskDetail;
use crate::actions::{self, idempotency};
use crate::models::{Task, TaskPolicy, User};

/// MOBILE-B33.
pub async fn store(user: Authenticated<User>, task: Task, request: Request) -> laravel::Result<Json<TaskDetail>> {
    user.authorize(TaskPolicy::view, &task).await?;

    idempotency::once(&user, &request, task.id, async || {
        let input: PromoteTask = request.validate().await?;
        user.authorize(TaskPolicy::update, &task).await?;

        actions::tasks::settle(actions::tasks::promote(&user, &task, input.revision).await?)
    })
    .await?;

    record(&user, &task).await
}
