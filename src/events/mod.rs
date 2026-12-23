use laravel::event::Event;
use laravel::str::Uuid;

use crate::models::NotificationSubject;

/// A task was given to someone other than whoever held it.
#[derive(Event)]
pub struct TaskAssigned {
    pub task_id: Uuid,
    pub owner_id: Uuid,
    pub actor_id: Uuid,
}

/// A note's content came to mention people it did not mention before.
#[derive(Event)]
pub struct NoteMentioned {
    pub note_id: Uuid,
    pub person_ids: Vec<Uuid>,
    pub actor_id: Uuid,
}

/// A comment written on a record mentions people.
#[derive(Event)]
pub struct CommentMentioned {
    pub subject_type: NotificationSubject,
    pub subject_id: Uuid,
    pub person_ids: Vec<Uuid>,
    pub actor_id: Uuid,
}

/// A reading or a target moved a KPI from any other status to off target.
#[derive(Event)]
pub struct KpiWentOffTarget {
    pub kpi_id: Uuid,
    pub actor_id: Uuid,
}

/// A reading or a target moved a KPI from off target to any other status.
#[derive(Event)]
pub struct KpiLeftOffTarget {
    pub kpi_id: Uuid,
}

/// A reading was added to a KPI, or one of a date was overwritten.
#[derive(Event)]
pub struct KpiReadingRecorded {
    pub kpi_id: Uuid,
}

/// AI-B13: this month's AI spending, held money included, is at or past the warning level.
#[derive(Event)]
pub struct AiBudgetNearlySpent {
    pub month: String,
}

/// AI-B13: the monthly limit refused an AI call.
#[derive(Event)]
pub struct AiBudgetRefused {
    pub month: String,
}

/// VOICE-B09: a private voice capture finished transcribing/planning and is ready in `/voice`.
#[derive(Event)]
pub struct VoiceCaptureReady {
    pub capture_id: Uuid,
    pub owner_id: Uuid,
}
