use laravel::prelude::*;

use super::api_tasks::record;
use super::task_restorations::RestoreTask;
use crate::actions::tasks::TaskDetail;
use crate::actions::{self, idempotency};
use crate::models::{Task, TaskPolicy, User};

/// MOBILE-B32.
pub async fn store(user: Authenticated<User>, task: Task, request: Request) -> laravel::Result<Json<TaskDetail>> {
    user.authorize(TaskPolicy::view, &task).await?;

    idempotency::once(&user, &request, task.id, async || {
        let input: RestoreTask = request.validate().await?;
        user.authorize(TaskPolicy::restore, &task).await?;

        actions::tasks::settle(actions::tasks::restore(&user, &task, input.revision, input.op).await?)
    })
    .await?;

    record(&user, &task).await
}
