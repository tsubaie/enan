use laravel::prelude::*;

use super::api_tasks::record;
use crate::actions::idempotency;
use crate::actions::tasks::{self, AtRevision, TaskDetail};
use crate::models::{Task, TaskPolicy, User};

pub async fn store(user: Authenticated<User>, task: Task, request: Request) -> laravel::Result<Json<TaskDetail>> {
    user.authorize(TaskPolicy::view, &task).await?;

    idempotency::once(&user, &request, task.id, async || {
        let input: AtRevision = request.validate().await?;

        tasks::reopen_for(&user, &task, input.revision).await
    })
    .await?;

    record(&user, &task).await
}
