use async_trait::async_trait;
use laravel::container::singleton;
use laravel::model::create;
use laravel::pagination::CursorPaginator;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use crate::models::{Task, TaskPolicy, TaskPriority, TaskStatus, User};
use crate::support::tasks::{Band, band_of, search_text, today};

/// How many rows one "Show more" adds (EP-B47).
const PAGE: u64 = 50;

/// The Tasks module's rules (ADR 0076). Handlers call these and nothing else.
#[async_trait]
pub trait TaskService: Send + Sync {
    /// Live top-level tasks, newest first.
    async fn list(&self) -> laravel::Result<CursorPaginator<TaskRow>>;

    /// One task by id, whether or not the current list shows it; `None` when it does not exist.
    async fn find(&self, id: Uuid) -> laravel::Result<Option<TaskDetail>>;

    /// TASKS-B01: a new task goes to the inbox, at the end of its siblings.
    async fn create(&self, user: &User, input: NewTask) -> laravel::Result<Task>;
}

#[laravel::input(fills = Task)]
#[validate(authorize(TaskPolicy::create))]
pub struct NewTask {
    #[validate(required, max_length(500))]
    pub title: String,
    #[validate(max_length(50000))]
    pub description: Option<String>,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<Date>,
}

/// A task as a list row shows it.
#[derive(Debug, Serialize)]
pub struct TaskRow {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub status: TaskStatus,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<Date>,
    pub band: Option<Band>,
}

/// A task as its record shows it.
#[derive(Debug, Serialize)]
pub struct TaskDetail {
    #[serde(flatten)]
    pub row: TaskRow,
    pub revision: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

impl TaskRow {
    fn of(task: Task, today: Date) -> Self {
        Self {
            band: band_of(task.status == TaskStatus::Completed, task.due_date, today),
            id: task.id,
            title: task.title,
            description: task.description,
            status: task.status,
            priority: task.priority,
            due_date: task.due_date,
        }
    }
}

pub struct Tasks;

#[singleton(as = dyn TaskService)]
async fn tasks() -> laravel::Result<Tasks> {
    Ok(Tasks)
}

#[async_trait]
impl TaskService for Tasks {
    async fn list(&self) -> laravel::Result<CursorPaginator<TaskRow>> {
        let today = today()?;

        let page = Task::query()
            .filter(Task::live() & Task::top_level())
            .order_by(Task::created_at.desc())
            .order_by(Task::id.desc())
            .cursor_paginate(PAGE)
            .await?;

        Ok(page.map(|task| TaskRow::of(task, today)))
    }

    async fn find(&self, id: Uuid) -> laravel::Result<Option<TaskDetail>> {
        let today = today()?;

        Ok(Task::find(id).await?.map(|task| TaskDetail {
            revision: task.revision,
            created_at: task.created_at,
            updated_at: task.updated_at,
            deleted_at: task.deleted_at,
            row: TaskRow::of(task, today),
        }))
    }

    async fn create(&self, user: &User, input: NewTask) -> laravel::Result<Task> {
        let last: Option<i64> = Task::query()
            .filter(Task::live() & Task::top_level())
            .max(Task::sort_order)
            .await?;

        let search_text = search_text(&input.title, input.description.as_deref());

        create!(Task {
            sort_order: last.map_or(0, |order| order + 1),
            search_text,
            created_by: user.id,
            updated_by: user.id,
            ..input
        })
        .await
    }
}
