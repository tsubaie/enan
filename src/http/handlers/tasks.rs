use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::Serialize;

use crate::models::{Task, TaskPolicy, TaskPriority, User};
use crate::services::tasks::{DeleteTask, EditTask, NewTask, TaskDetail, TaskQuery, TaskService, Write};
use crate::support::locale::Locale;
use crate::support::tasks::{TaskSort, TaskView, today};

#[laravel::query]
pub struct TaskFilters {
    view: Option<TaskView>,
    #[validate(max_length(200))]
    q: Option<String>,
    sort: Option<TaskSort>,
    /// TASKS-B05: the facets.
    priority: Option<TaskPriority>,
    due: Option<Date>,
    /// The open record (ADR 0086).
    panel: Option<Uuid>,
}

/// What the list was resolved to, so the page can show it.
#[derive(Serialize)]
struct Applied {
    view: TaskView,
    q: Option<String>,
    sort: Option<TaskSort>,
    priority: Option<TaskPriority>,
    due: Option<Date>,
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
        priority: filters.priority,
        due: filters.due,
    };
    let applied = Applied {
        view: query.view,
        q: query.search.clone(),
        sort: query.sort,
        priority: query.priority,
        due: query.due,
        default_view,
    };
    let (list, counts, counted) = (tasks.clone(), tasks.clone(), query.clone());

    Ok(inertia::render(
        "tasks/Index",
        props! {
            tasks => inertia::scroll_with(async move || list.list(&query).await),
            counts => inertia::lazy(async move || counts.counts(&counted).await),
            filters => applied,
            detail => inertia::lazy(async move || open_record(&user, &*tasks, filters.panel).await),
            today => today()?,
            messages => Locale::of(&request).messages(&["common", "tasks", "errors"]),
        },
    ))
}

/// The record `?panel=` names. One that is missing or not the reader's to see is no record at all
/// (EP-B04), so the page does not say which it was.
async fn open_record(user: &User, tasks: &dyn TaskService, panel: Option<Uuid>) -> laravel::Result<Option<TaskDetail>> {
    let Some(id) = panel else {
        return Ok(None);
    };
    let Some(task) = tasks.task(id).await? else {
        return Ok(None);
    };

    if !user.can(TaskPolicy::view, &task).await? {
        return Ok(None);
    }

    tasks.detail(task).await.map(Some)
}

pub async fn store(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    Valid(input): Valid<NewTask>,
) -> laravel::Result<Redirect> {
    let subtask = input.parent_id.is_some();

    let Some(task) = tasks.create(&user, input).await? else {
        invalid!(parent_id => "rule_violation");
    };

    // TASKS-B08: a subtask is added from its parent's record, which stays open...
    if subtask {
        return Ok(Redirect::back());
    }

    // A new task is in the inbox, so the list behind its record shows every open task...
    Ok(redirect!(index).with_query([("view", "all".to_owned()), ("panel", task.id.to_string())]))
}

pub async fn update(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    task: Task,
    Valid(input): Valid<EditTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::update, &task).await?;

    answer(tasks.update(&user, &task, input).await?)
}

pub async fn destroy(
    user: Authenticated<User>,
    tasks: Inject<dyn TaskService>,
    task: Task,
    Valid(input): Valid<DeleteTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::delete, &task).await?;

    answer(tasks.delete(&user, &task, input).await?)
}

/// The page asks for its props again after a write, so every outcome goes back to it. The error
/// codes are keys of the `errors` messages; the page words them.
pub fn answer(write: Write) -> laravel::Result<Redirect> {
    match write {
        Write::Done => Ok(Redirect::back()),
        Write::Stale => invalid!(revision => "conflict"),
        Write::Refused => invalid!(status => "rule_violation"),
    }
}
