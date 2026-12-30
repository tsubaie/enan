use laravel::http::StatusCode;
use laravel::prelude::*;
use laravel::validation::invalid;
use serde_json::json;

use super::api_tasks::record;
use super::task_completions::{CompleteTask, UndoCompletion};
use crate::actions::idempotency;
use crate::actions::tasks::{self, Completion, TaskDetail};
use crate::models::{Task, TaskPolicy, User};

/// MOBILE-B19: completing a task with open subtasks says how many are open, and `force` completes them too.
pub async fn store(user: Authenticated<User>, task: Task, request: Request) -> laravel::Result<Response> {
    let mut open = None;
    let completed = idempotency::once(&user, &request, task.id, async || {
        let input: CompleteTask = request.validate().await?;

        match tasks::complete_for(&user, &task, input.revision, input.op, input.force).await? {
            Completion::Done => Ok(()),
            Completion::Stale => invalid!(revision => "conflict"),
            Completion::OpenSubtasks(count) => {
                open = Some(count);
                invalid!(subtasks => "rule_violation")
            }
        }
    })
    .await;

    if let Some(open) = open {
        let refusal = json!({
            "message": "rule_violation",
            "errors": { "subtasks": ["rule_violation"] },
            "open_subtasks": open,
        });

        return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(refusal)).into_response());
    }
    completed?;

    Ok(record(&user, &task).await?.into_response())
}

pub async fn destroy(user: Authenticated<User>, task: Task, request: Request) -> laravel::Result<Json<TaskDetail>> {
    idempotency::once(&user, &request, task.id, async || {
        let input: UndoCompletion = request.validate().await?;
        user.authorize(TaskPolicy::work, &task).await?;

        tasks::settle(tasks::undo_completion(&user, &task, input.op).await?)
    })
    .await?;

    record(&user, &task).await
}
