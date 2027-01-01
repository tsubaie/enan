use laravel::auth::{Access, policy};
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::User;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum, JsonSchema)]
pub enum NotificationKind {
    #[serde(rename = "task.assigned")]
    TaskAssigned,
    #[serde(rename = "task.due_today")]
    TaskDueToday,
    #[serde(rename = "task.overdue")]
    TaskOverdue,
    #[serde(rename = "task.snooze_ended")]
    TaskSnoozeEnded,
    #[serde(rename = "note.mentioned")]
    NoteMentioned,
    #[serde(rename = "comment.mentioned")]
    CommentMentioned,
    #[serde(rename = "kpi.off_target")]
    KpiOffTarget,
    #[serde(rename = "kpi.reading_due")]
    KpiReadingDue,
    #[serde(rename = "ai.model_retiring")]
    AiModelRetiring,
    #[serde(rename = "ai.budget_warning")]
    AiBudgetWarning,
    #[serde(rename = "ai.budget_reached")]
    AiBudgetReached,
    #[serde(rename = "voice.ready")]
    VoiceReady,
}

/// The kind of record a line is about, named as the comments table names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NotificationSubject {
    Task,
    Note,
    Kpi,
    Person,
    AiSlot,
    /// A month of AI spending; no record, the id spells the month.
    AiBudget,
    /// A recorder's own private voice capture ready for review (`VOICE-B09`).
    VoiceCapture,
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

    #[belongs_to(foreign_key = "actor_id")]
    pub actor: BelongsTo<Option<User>>,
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
