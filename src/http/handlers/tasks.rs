use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;

use crate::models::{TaskPolicy, User};
use crate::services::tasks::{NewTask, TaskService};
use crate::support::locale::Locale;
use crate::support::tasks::today;

#[laravel::query]
pub struct TaskFilters {
    /// The open record (ADR 0086).
    panel: Option<Uuid>,
}

pub async fn index(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    Query(filters): Query<TaskFilters>,
    request: Request,
) -> laravel::Result<Page> {
    user.authorize(TaskPolicy::view_any, ()).await?;

    let list = tasks.clone();

    Ok(inertia::render(
        "tasks/Index",
        props! {
            tasks => inertia::scroll_with(async move || list.list().await),
            detail => inertia::lazy(async move || match filters.panel {
                Some(id) => tasks.find(id).await,
                None => Ok(None),
            }),
            today => today()?,
            messages => Locale::of(&request).messages(&["common", "tasks", "errors"]),
        },
    ))
}

pub async fn store(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    Valid(input): Valid<NewTask>,
) -> laravel::Result<Redirect> {
    let task = tasks.create(&user, input).await?;

    Ok(redirect!(index).with_query([("panel", task.id.to_string())]))
}
