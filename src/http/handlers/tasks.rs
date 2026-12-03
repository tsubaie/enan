use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;

use crate::models::{TaskPolicy, User};
use crate::services::tasks::{NewTask, TaskQuery, TaskService};
use crate::support::locale::Locale;
use crate::support::tasks::{TaskSort, TaskView, today};

#[laravel::query]
pub struct TaskFilters {
    view: Option<TaskView>,
    #[validate(max_length(200))]
    q: Option<String>,
    sort: Option<TaskSort>,
    /// The open record (ADR 0086).
    panel: Option<Uuid>,
}

/// What the list was resolved to, so the page can show it.
#[derive(Serialize)]
struct Applied {
    view: TaskView,
    q: Option<String>,
    sort: Option<TaskSort>,
    default_view: TaskView,
}

pub async fn index(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    Query(filters): Query<TaskFilters>,
    request: Request,
) -> laravel::Result<Page> {
    user.authorize(TaskPolicy::view_any, ()).await?;

    let default_view = tasks.default_view().await?;
    let query = TaskQuery {
        view: filters.view.unwrap_or(default_view),
        search: filters.q,
        sort: filters.sort,
    };
    let applied = Applied {
        view: query.view,
        q: query.search.clone(),
        sort: query.sort,
        default_view,
    };
    let (list, counts, search) = (tasks.clone(), tasks.clone(), query.search.clone());

    Ok(inertia::render(
        "tasks/Index",
        props! {
            tasks => inertia::scroll_with(async move || list.list(&query).await),
            counts => inertia::lazy(async move || counts.counts(search.as_deref()).await),
            filters => applied,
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

    // A new task is in the inbox, so the list behind its record shows every open task...
    Ok(redirect!(index).with_query([("view", "all".to_owned()), ("panel", task.id.to_string())]))
}
