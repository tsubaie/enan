use std::collections::HashMap;

use laravel::db;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{AuditEntry, Task, TaskCompletionItem, TaskStatus, ViewerScope};
use crate::support::tasks::timezone;

/// HOME-B20: how many days before today the counters look back.
const PAST_DAYS: i64 = 13;

/// A finished day, and the moment it ended in the workspace's time zone.
#[derive(Clone, Copy, Debug)]
pub struct PastDay {
    pub date: Date,
    pub end: Timestamp,
}

/// Oldest first, up to yesterday.
pub fn past_days(today: Date) -> laravel::Result<Vec<PastDay>> {
    let zone = timezone();

    (1..=PAST_DAYS)
        .rev()
        .map(|back| {
            let date = today.saturating_sub(back.days());
            let next = date.saturating_add(1.days());

            Ok(PastDay {
                date,
                end: next.at(0, 0, 0, 0).in_tz(&zone)?.timestamp(),
            })
        })
        .collect()
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct TaskTrends {
    /// What was due on each day, finished or not.
    pub due: Vec<u64>,
    pub overdue: Vec<u64>,
    pub waiting: Vec<u64>,
}

/// The changes that move a counter; every other entry in the log is left unread.
const MOVES: [&str; 10] = [
    "task.status_changed",
    "task.due_date_changed",
    "task.snoozed",
    "task.unsnoozed",
    "task.completed",
    "task.completion_undone",
    "task.closed",
    "task.reopened",
    "task.deleted",
    "task.restored",
];

#[derive(db::FromRow)]
struct Now {
    id: Uuid,
    created_at: Timestamp,
    status: TaskStatus,
    due_date: Option<Date>,
    snoozed_until: Option<Date>,
    deleted_at: Option<Timestamp>,
}

#[derive(db::FromRow)]
struct Change {
    action: String,
    subject_id: Uuid,
    details: Option<Value>,
    created_at: Timestamp,
}

/// What of a task the counters read, as it stood at some moment.
struct Past {
    created_at: Timestamp,
    status: TaskStatus,
    due_date: Option<Date>,
    snoozed_until: Option<Date>,
    deleted: bool,
    /// The statuses its completions replaced, the latest last.
    replaced: Vec<TaskStatus>,
}

impl Past {
    /// Takes one recorded change back.
    fn undo(&mut self, entry: &Change) {
        let from = |field: &str| {
            entry
                .details
                .as_ref()
                .and_then(|details| details.pointer(&format!("/changes/{field}/from")))
                .and_then(Value::as_str)
        };
        let day = |field: &str| from(field).and_then(|text| text.parse().ok());

        match entry.action.as_str() {
            "task.status_changed" => {
                if let Some(status) = from("status").and_then(|text| serde_json::from_value(text.into()).ok()) {
                    self.status = status;
                }
            }
            "task.due_date_changed" => self.due_date = day("due_date"),
            "task.snoozed" | "task.unsnoozed" => self.snoozed_until = day("snoozed_until"),
            "task.completed" => self.status = self.replaced.pop().unwrap_or_default(),
            // shortcut: closing does not record the status it replaced, so a closed task counts as open but not as waiting; record it when that matters.
            "task.closed" => self.status = TaskStatus::default(),
            "task.reopened" | "task.completion_undone" => self.status = TaskStatus::Completed,
            "task.deleted" => self.deleted = false,
            "task.restored" => self.deleted = true,
            _ => {}
        }
    }

    fn open(&self, day: Date) -> bool {
        !matches!(self.status, TaskStatus::Completed | TaskStatus::Closed)
            && self.snoozed_until.is_none_or(|until| until <= day)
    }
}

/// HOME-B20: the counters as each day ended, worked back from the tasks as they are now through the
/// audit log, so a task that was since moved, finished or deleted still counts on the days it did.
pub async fn trends(days: &[PastDay], viewer: Option<ViewerScope>) -> laravel::Result<TaskTrends> {
    let Some(since) = days.first().map(|day| day.end) else {
        return Ok(TaskTrends::default());
    };
    let tasks: Vec<Now> = Task::query()
        .filter(Task::top_level() & (Task::live() | Task::deleted_at.ge(since)))
        .filter(
            (Task::status.ne(TaskStatus::Completed) & Task::status.ne(TaskStatus::Closed))
                | Task::completed_at.ge(since)
                | Task::closed_at.ge(since),
        )
        .filter(Task::directly_visible_to(viewer))
        .select_column(Task::id)
        .select(["id", "created_at", "status", "due_date", "snoozed_until", "deleted_at"])
        .get()
        .await?;

    let mut past: HashMap<Uuid, Past> = tasks
        .into_iter()
        .map(|task| {
            (
                task.id,
                Past {
                    created_at: task.created_at,
                    status: task.status,
                    due_date: task.due_date,
                    snoozed_until: task.snoozed_until,
                    deleted: task.deleted_at.is_some(),
                    replaced: Vec::new(),
                },
            )
        })
        .collect();
    let completions = TaskCompletionItem::query()
        .filter(TaskCompletionItem::created_at.ge(since))
        .order_by(TaskCompletionItem::completed_revision)
        .get()
        .await?;

    for item in completions {
        if let Some(task) = past.get_mut(&item.task_id) {
            task.replaced.push(item.previous_status);
        }
    }

    // Read by date, not by a list of the tasks: PostgreSQL takes at most 65,535 values in one statement.
    let entries: Vec<Change> = AuditEntry::query()
        .filter(AuditEntry::created_at.ge(since) & AuditEntry::action.is_in(MOVES))
        .order_by(AuditEntry::created_at.desc())
        .order_by(AuditEntry::id.desc())
        .select_column(AuditEntry::id)
        .select(["action", "subject_id", "details", "created_at"])
        .get()
        .await?;
    let mut entries = entries.iter().peekable();
    let mut trends = TaskTrends::default();

    for day in days.iter().rev() {
        while let Some(entry) = entries.next_if(|entry| entry.created_at >= day.end) {
            if let Some(task) = past.get_mut(&entry.subject_id) {
                task.undo(entry);
            }
        }

        let there = || past.values().filter(|task| task.created_at < day.end && !task.deleted);
        let count = |holds: &dyn Fn(&Past) -> bool| there().filter(|task| holds(task)).count() as u64;

        trends.due.push(count(&|task| {
            task.due_date == Some(day.date) && task.status != TaskStatus::Closed
        }));
        trends.overdue.push(count(&|task| {
            task.open(day.date) && task.due_date.is_some_and(|due| due < day.date)
        }));
        trends.waiting.push(count(&|task| {
            task.open(day.date) && task.status == TaskStatus::WaitingOn
        }));
    }

    trends.due.reverse();
    trends.overdue.reverse();
    trends.waiting.reverse();

    Ok(trends)
}
