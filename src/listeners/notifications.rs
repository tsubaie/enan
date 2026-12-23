use laravel::event::{Event, listener};

use crate::actions::notifications::{clear, emit, emit_to_users, tell_admins_of_budget};
use crate::events::{
    AiBudgetNearlySpent, AiBudgetRefused, CommentMentioned, KpiLeftOffTarget, KpiReadingRecorded, KpiWentOffTarget,
    NoteMentioned, TaskAssigned, VoiceCaptureReady,
};
use crate::models::{Kpi, NotificationKind, NotificationSubject};

/// The change is already saved when a listener runs (ADR 0096), so a line that cannot be written
/// is logged and lost; it must not make the change look failed to whoever made it.
fn logged(written: laravel::Result<()>) {
    if let Err(error) = written {
        tracing::error!(%error, "A notification was not written");
    }
}

/// NOTIF-B14.
#[listener]
pub async fn tell_the_new_owner(event: Event<TaskAssigned>) {
    logged(
        emit(
            Some(event.actor_id),
            NotificationKind::TaskAssigned,
            (NotificationSubject::Task, event.task_id),
            &[event.owner_id],
        )
        .await,
    );
}

/// NOTIF-B15.
#[listener]
pub async fn tell_those_a_note_mentions(event: Event<NoteMentioned>) {
    logged(
        emit(
            Some(event.actor_id),
            NotificationKind::NoteMentioned,
            (NotificationSubject::Note, event.note_id),
            &event.person_ids,
        )
        .await,
    );
}

/// NOTIF-B16.
#[listener]
pub async fn tell_those_a_comment_mentions(event: Event<CommentMentioned>) {
    logged(
        emit(
            Some(event.actor_id),
            NotificationKind::CommentMentioned,
            (event.subject_type, event.subject_id),
            &event.person_ids,
        )
        .await,
    );
}

/// NOTIF-B17.
#[listener]
pub async fn tell_the_owner_a_kpi_is_off_target(event: Event<KpiWentOffTarget>) {
    let owner = match Kpi::find(event.kpi_id).await {
        Ok(kpi) => kpi.and_then(|kpi| kpi.owner_id),
        Err(error) => return logged(Err(error)),
    };
    let Some(owner) = owner else { return };

    logged(
        emit(
            Some(event.actor_id),
            NotificationKind::KpiOffTarget,
            (NotificationSubject::Kpi, event.kpi_id),
            &[owner],
        )
        .await,
    );
}

/// NOTIF-B17: a KPI no longer off target is no longer news, so its line is read for everyone.
#[listener]
pub async fn clear_a_kpis_off_target_lines(event: Event<KpiLeftOffTarget>) {
    logged(clear(&[NotificationKind::KpiOffTarget], event.kpi_id).await);
}

/// NOTIF-B12: the reading a reminder asked for is in, so the reminder is read for everyone. An
/// "off target" line stays while the KPI is off target: another bad reading does not make it old news.
#[listener]
pub async fn clear_a_kpis_reading_lines(event: Event<KpiReadingRecorded>) {
    logged(clear(&[NotificationKind::KpiReadingDue], event.kpi_id).await);
}

/// AI-B13.
#[listener]
pub async fn tell_admins_the_budget_is_nearly_spent(event: Event<AiBudgetNearlySpent>) {
    logged(tell_admins_of_budget(NotificationKind::AiBudgetWarning, &event.month).await);
}

/// AI-B13.
#[listener]
pub async fn tell_admins_the_budget_refused_a_call(event: Event<AiBudgetRefused>) {
    logged(tell_admins_of_budget(NotificationKind::AiBudgetReached, &event.month).await);
}

/// VOICE-B09: notify only the recorder when their private voice capture is ready in `/voice`.
#[listener]
pub async fn tell_the_recorder_voice_is_ready(event: Event<VoiceCaptureReady>) {
    logged(
        emit_to_users(
            None,
            NotificationKind::VoiceReady,
            (NotificationSubject::VoiceCapture, event.capture_id),
            &[event.owner_id],
        )
        .await,
    );
}
