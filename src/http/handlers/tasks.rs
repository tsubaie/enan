use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions;
use crate::actions::tasks::{EditTask, NewTask, TaskFilters, Write};
use crate::models::{Task, TaskPolicy, TaskPriority, User};
use crate::support::locale::Locale;
use crate::support::tasks::{TaskSort, TaskView, today};

#[laravel::input]
#[derive(JsonSchema)]
#[validate(authorize(TaskPolicy::view, route))]
pub struct DeleteTask {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub op: Uuid,
    #[validate(max_length(1000))]
    pub reason: Option<String>,
}

#[derive(Serialize)]
struct Applied {
    view: TaskView,
    q: Option<String>,
    sort: Option<TaskSort>,
    priority: Option<TaskPriority>,
    due: Option<Date>,
    owner: Option<Uuid>,
    committee: Option<Uuid>,
    default_view: TaskView,
}

pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<TaskFilters>,
    request: Request,
) -> laravel::Result<Page> {
    user.authorize(TaskPolicy::view_any, ()).await?;

    let viewer = user.viewer_scope().await?;
    let default_view = actions::tasks::default_view(viewer).await?;
    let query = filters.query(default_view, viewer);
    let applied = Applied {
        view: query.view,
        q: query.search.clone(),
        sort: query.sort,
        priority: query.priority,
        due: query.due,
        owner: query.owner,
        committee: query.committee,
        default_view,
    };
    let counted = query.clone();
    let narrowed = filters.committee;

    Ok(inertia::render(
        "tasks/Index",
        props! {
            tasks => inertia::scroll_with(async move || actions::tasks::list(&query, None).await),
            counts => inertia::lazy(async move || actions::tasks::counts(&counted).await),
            filters => applied,
            detail => inertia::lazy(async move || actions::tasks::open_record(&user, filters.panel).await),
            today => today()?,
            assignees => inertia::lazy(actions::people::assignable),
            mentionable => inertia::defer(actions::people::directory),
            committees => inertia::lazy(async move || actions::committees::choices(narrowed, viewer).await),
            messages => Locale::of(&request).messages(&["common", "tasks", "committees", "errors"]),
        },
    ))
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewTask>) -> laravel::Result<Redirect> {
    let task = actions::tasks::add(&user, input).await?;

    if task.parent_id.is_some() {
        return Ok(Redirect::back());
    }

    Ok(redirect!(index).with_query([("view", "all".to_owned()), ("panel", task.id.to_string())]))
}

pub async fn update(user: Authenticated<User>, task: Task, Valid(input): Valid<EditTask>) -> laravel::Result<Redirect> {
    actions::tasks::change(&user, &task, input).await?;

    Ok(Redirect::back())
}

pub async fn destroy(
    user: Authenticated<User>,
    task: Task,
    Valid(input): Valid<DeleteTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::delete, &task).await?;

    answer(actions::tasks::delete(&user, &task, input.revision, input.op, input.reason).await?)
}

pub fn answer(write: Write) -> laravel::Result<Redirect> {
    actions::tasks::settle(write)?;

    Ok(Redirect::back())
}
