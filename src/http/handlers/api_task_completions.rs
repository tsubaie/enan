use std::collections::BTreeMap;

use laravel::http::StatusCode;
use laravel::prelude::*;
use laravel::validation::invalid;
use schemars::JsonSchema;
use serde::Serialize;

use super::api_tasks::record;
use super::task_completions::{CompleteTask, UndoCompletion};
use crate::actions::idempotency;
use crate::actions::tasks::{self, Completion, TaskDetail};
use crate::models::{Task, TaskPolicy, User};

#[derive(Serialize, JsonSchema)]
pub struct CompletionRefusal {
    message: String,
    errors: BTreeMap<String, Vec<String>>,
    /// How many subtasks are open, when they are what stands in the way.
    #[serde(skip_serializing_if = "Option::is_none")]
    open_subtasks: Option<usize>,
}

/// MOBILE-B19: completing a task with open subtasks says how many are open, and `force` completes them too.
pub async fn store(user: Authenticated<User>, task: Task, request: Request) -> laravel::Result<Response> {
    user.authorize(TaskPolicy::view, &task).await?;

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
        let refusal = CompletionRefusal {
            message: "rule_violation".to_owned(),
            errors: BTreeMap::from([("subtasks".to_owned(), vec!["rule_violation".to_owned()])]),
            open_subtasks: Some(open),
        };

        return Ok((StatusCode::UNPROCESSABLE_ENTITY, Json(refusal)).into_response());
    }
    completed?;

    Ok(record(&user, &task).await?.into_response())
}

pub async fn destroy(user: Authenticated<User>, task: Task, request: Request) -> laravel::Result<Json<TaskDetail>> {
    user.authorize(TaskPolicy::view, &task).await?;

    idempotency::once(&user, &request, task.id, async || {
        let input: UndoCompletion = request.validate().await?;
        user.authorize(TaskPolicy::work, &task).await?;

        tasks::settle(tasks::undo_completion(&user, &task, input.op).await?)
    })
    .await?;

    record(&user, &task).await
}
