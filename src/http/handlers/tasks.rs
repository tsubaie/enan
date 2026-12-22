use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::validation::invalid;
use serde::Serialize;

use crate::actions;
use crate::actions::tasks::{EditTask, NewTask, TaskDetail, TaskQuery, Write};
use crate::models::{Committee, CommitteePolicy, Note, NotePolicy, Task, TaskPolicy, TaskPriority, User, ViewerScope};
use crate::support::locale::Locale;
use crate::support::tasks::{TaskSort, TaskView, today};

#[laravel::input]
#[validate(authorize(TaskPolicy::view, route))]
pub struct DeleteTask {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub op: Uuid,
    #[validate(max_length(1000))]
    pub reason: Option<String>,
}

#[laravel::query]
pub struct TaskFilters {
    view: Option<TaskView>,
    #[validate(max_length(200))]
    q: Option<String>,
    sort: Option<TaskSort>,
    priority: Option<TaskPriority>,
    due: Option<Date>,
    owner: Option<Uuid>,
    committee: Option<Uuid>,
    panel: Option<Uuid>,
}

impl TaskFilters {
    pub fn query(&self, default_view: TaskView, viewer: Option<ViewerScope>) -> TaskQuery {
        TaskQuery {
            view: self.view.unwrap_or(default_view),
            search: self.q.clone(),
            sort: self.sort,
            priority: self.priority,
            due: self.due,
            owner: self.owner,
            committee: self.committee,
            viewer,
        }
    }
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
            detail => inertia::lazy(async move || open_record(&user, filters.panel).await),
            today => today()?,
            assignees => inertia::lazy(actions::people::assignable),
            mentionable => inertia::defer(actions::people::directory),
            committees => inertia::lazy(async move || actions::committees::choices(narrowed, viewer).await),
            messages => Locale::of(&request).messages(&["common", "tasks", "committees", "errors"]),
        },
    ))
}

pub async fn open_record(user: &User, panel: Option<Uuid>) -> laravel::Result<Option<TaskDetail>> {
    let Some(id) = panel else {
        return Ok(None);
    };
    let Some(task) = Task::find(id).await? else {
        return Ok(None);
    };

    if !user.can(TaskPolicy::view, &task).await? {
        return Ok(None);
    }

    let can_comment = user.can(TaskPolicy::comment, &task).await?;

    actions::tasks::detail(task, user, can_comment).await.map(Some)
}

/// What the page and the connector (MCP-B18) both do with a new task.
pub async fn add(user: &User, input: NewTask) -> laravel::Result<Task> {
    if let Some(parent_id) = input.parent_id
        && let Some(parent) = Task::find(parent_id).await?
    {
        user.authorize(TaskPolicy::work, &parent).await?;
    }
    if let Some(committee_id) = input.committee_id
        && let Some(committee) = Committee::find(committee_id).await?
    {
        user.authorize(CommitteePolicy::view, &committee).await?;
    }
    if let Some(note_id) = input.source_note_id
        && let Some(note) = Note::find(note_id).await?
    {
        user.authorize(NotePolicy::update, &note).await?;
    }

    let Some(task) = actions::tasks::create(user, input).await? else {
        invalid!(parent_id => "rule_violation");
    };

    Ok(task)
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewTask>) -> laravel::Result<Redirect> {
    let task = add(&user, input).await?;

    if task.parent_id.is_some() {
        return Ok(Redirect::back());
    }

    Ok(redirect!(index).with_query([("view", "all".to_owned()), ("panel", task.id.to_string())]))
}

/// What the page and the connector (MCP-B18) both do with an edit.
pub async fn change(user: &User, task: &Task, input: EditTask) -> laravel::Result<()> {
    user.authorize(TaskPolicy::update, task).await?;

    if let Some(Some(committee_id)) = input.committee_id.present()
        && Some(*committee_id) != task.committee_id
        && let Some(committee) = Committee::find(*committee_id).await?
    {
        user.authorize(CommitteePolicy::view, &committee).await?;
    }

    if !actions::committees::takes_work(input.committee_id.present(), task.committee_id).await? {
        invalid!(committee_id => "archived");
    }

    settle(actions::tasks::update(user, task, input).await?)
}

pub async fn update(user: Authenticated<User>, task: Task, Valid(input): Valid<EditTask>) -> laravel::Result<Redirect> {
    change(&user, &task, input).await?;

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
    settle(write)?;

    Ok(Redirect::back())
}

pub fn settle(write: Write) -> laravel::Result<()> {
    match write {
        Write::Done => Ok(()),
        Write::Stale => invalid!(revision => "conflict"),
        Write::Refused => invalid!(status => "rule_violation"),
    }
}
