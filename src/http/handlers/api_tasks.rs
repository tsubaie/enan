use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::task;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::tasks::{EditTask, TaskCounts, TaskDetail, TaskFilters, TaskRow};
use crate::actions::{self, idempotency};
use crate::models::{Task, TaskPolicy, User};
use crate::support::json_schema::{Day, Page};
use crate::support::tasks::{TaskView, today};

#[derive(Serialize, JsonSchema)]
pub struct Tasks {
    #[schemars(with = "Day")]
    today: Date,
    /// The view that was asked for, or the member's usual one.
    view: TaskView,
    counts: TaskCounts,
    #[schemars(with = "Page<TaskRow>")]
    tasks: Paginator<TaskRow>,
}

/// MOBILE-B17: a page of the list, with the count of every view.
pub async fn index(user: Authenticated<User>, Query(filters): Query<TaskFilters>) -> laravel::Result<Json<Tasks>> {
    user.authorize(TaskPolicy::view_any, ()).await?;

    let viewer = user.viewer_scope().await?;
    let query = filters.query(actions::tasks::default_view(viewer).await?, viewer);
    let (tasks, counts) = task::try_join!(actions::tasks::list(&query, None), actions::tasks::counts(&query))?;

    Ok(Json(Tasks {
        today: today()?,
        view: query.view,
        counts,
        tasks,
    }))
}

pub async fn show(user: Authenticated<User>, task: Task) -> laravel::Result<Json<TaskDetail>> {
    record(&user, &task).await
}

/// MOBILE-B18: changes only the fields that are sent.
pub async fn update(user: Authenticated<User>, task: Task, request: Request) -> laravel::Result<Json<TaskDetail>> {
    idempotency::once(&user, &request, task.id, async || {
        let input: EditTask = request.validate().await?;

        actions::tasks::change(&user, &task, input).await
    })
    .await?;

    record(&user, &task).await
}

/// MOBILE-B18: every answer is the task as it is now, by what the member may see now.
pub async fn record(user: &User, task: &Task) -> laravel::Result<Json<TaskDetail>> {
    Ok(Json(
        actions::tasks::open_record(user, Some(task.id)).await?.or_abort(404)?,
    ))
}
