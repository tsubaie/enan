use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::TaskStatus;

/// One act of completing a task, with the subtasks it took with it (TASKS-B02a).
#[model]
pub struct TaskCompletion {
    pub id: Uuid,
    pub root_task_id: Uuid,
    pub actor_id: Option<Uuid>,
    pub undone_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One row a completion changed, and what it held before.
#[model]
pub struct TaskCompletionItem {
    pub id: Uuid,
    pub completion_id: Uuid,
    pub task_id: Uuid,
    pub previous_status: TaskStatus,
    pub completed_revision: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
