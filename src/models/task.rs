use std::sync::atomic::{AtomicI64, Ordering};

use laravel::auth::policy;
use laravel::db::Condition;
use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::models::User;
use crate::support::tasks::search_text;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    #[default]
    Inbox,
    NextAction,
    WaitingOn,
    Someday,
    Completed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    Medium,
    High,
    Urgent,
}

#[model]
pub struct Task {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub title: String,
    pub description: Option<String>,
    #[default]
    pub status: TaskStatus,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<Date>,
    pub completed_at: Option<Timestamp>,
    pub parent_id: Option<Uuid>,
    #[default]
    pub sort_order: i64,
    #[default]
    #[serde(skip)]
    pub search_text: String,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub deleted_op_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    /// TASKS-B08: the live checklist, and the part of it that is done.
    #[has_many(foreign_key = "parent_id", filter = Task::deleted_at.is_null())]
    pub subtasks: HasMany<Task>,
    #[has_many(
        foreign_key = "parent_id",
        filter = Task::deleted_at.is_null() & Task::status.eq(TaskStatus::Completed)
    )]
    pub done_subtasks: HasMany<Task>,
}

// The framework's soft deletes add the column only, so every query goes through these scopes...
impl Task {
    pub fn live() -> Condition {
        Task::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        Task::deleted_at.is_not_null()
    }

    pub fn top_level() -> Condition {
        Task::parent_id.is_null()
    }
}

pub struct TaskPolicy;

// One workspace: everyone who can sign in works on the same tasks...
#[policy]
impl TaskPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(_user: &User, _task: &Task) -> bool {
        true
    }

    pub fn create(_user: &User) -> bool {
        true
    }

    pub fn update(_user: &User, _task: &Task) -> bool {
        true
    }

    pub fn delete(_user: &User, _task: &Task) -> bool {
        true
    }

    pub fn delete_any(_user: &User) -> bool {
        true
    }

    pub fn restore(_user: &User, _task: &Task) -> bool {
        true
    }
}

#[factory(Task)]
pub struct TaskFactory;

impl TaskFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Task> {
        let title = fake.sentence();

        create!(Task {
            search_text: search_text(&title, None),
            title: title,
        })
    }

    /// Sets the title together with the text search reads.
    pub fn titled(self, title: &'static str) -> Self {
        self.state(move |task, _| task.title(title).search_text(search_text(title, None)))
    }

    pub fn status(self, status: TaskStatus) -> Self {
        self.state(move |task, _| task.status(status))
    }

    pub fn priority(self, priority: TaskPriority) -> Self {
        self.state(move |task, _| task.priority(priority))
    }

    pub fn due(self, date: Date) -> Self {
        self.state(move |task, _| task.due_date(date))
    }

    pub fn completed(self) -> Self {
        self.state(|task, _| task.status(TaskStatus::Completed).completed_at(laravel::now()))
    }

    pub fn subtask_of(self, parent: &Task) -> Self {
        // A factory's `sequence` restarts with each `create`, so positions come from one counter...
        static NEXT: AtomicI64 = AtomicI64::new(0);
        let parent = parent.id;

        self.state(move |task, _| task.parent_id(parent).sort_order(NEXT.fetch_add(1, Ordering::Relaxed)))
    }

    pub fn trashed(self) -> Self {
        self.state(|task, _| {
            task.deleted_at(laravel::now().minus(1.minutes()))
                .deleted_op_id(laravel::str::uuid7())
        })
    }
}
