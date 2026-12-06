use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
pub enum NotificationKind {
    #[serde(rename = "task.assigned")]
    TaskAssigned,
    #[serde(rename = "task.due_today")]
    TaskDueToday,
    #[serde(rename = "task.overdue")]
    TaskOverdue,
    #[serde(rename = "note.mentioned")]
    NoteMentioned,
    #[serde(rename = "comment.mentioned")]
    CommentMentioned,
    #[serde(rename = "kpi.off_target")]
    KpiOffTarget,
    #[serde(rename = "kpi.reading_due")]
    KpiReadingDue,
}

/// The kind of record a line is about, named as the comments table names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NotificationSubject {
    Task,
    Note,
    Kpi,
    Person,
}

impl NotificationSubject {
    /// NOTIF-B05: where a line takes its reader.
    pub fn href(self, id: Uuid) -> String {
        match self {
            // The tasks list opens on a view that may not hold the task; All holds every open one.
            Self::Task => format!("/tasks?view=all&panel={id}"),
            Self::Note => format!("/notes?panel={id}"),
            Self::Kpi => format!("/kpis?panel={id}"),
            Self::Person => format!("/people?panel={id}"),
        }
    }
}

/// NOTIF-I01: one line for one member. `created_at` is when it last happened; `read_at` empty is unread.
#[model]
pub struct Notification {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: NotificationKind,
    pub subject_type: NotificationSubject,
    pub subject_id: Uuid,
    /// Who caused it; nobody for a reminder.
    pub actor_id: Option<Uuid>,
    pub read_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// NOTIF-I03: a line is its member's alone; to anyone else it does not exist.
pub struct NotificationPolicy;

#[policy]
impl NotificationPolicy {
    pub fn read(user: &User, notification: &Notification) -> Access {
        if notification.user_id == user.id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}
