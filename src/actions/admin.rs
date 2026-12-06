use laravel::time::Timestamp;
use serde::Serialize;

use crate::actions::{self, audit, backups};
use crate::models::{Committee, CommitteeStatus, Kpi, Note, Objective, Person, QueuedJob, Role, Task, TaskStatus};

#[derive(Serialize)]
pub struct MemberCounts {
    pub active: usize,
    pub admins: usize,
}

#[derive(Serialize)]
pub struct WorkspaceStats {
    pub open_tasks: u64,
    pub overdue_tasks: u64,
    pub live_notes: u64,
    pub archived_notes: u64,
    pub active_committees: u64,
    pub total_committees: u64,
    pub live_kpis: u64,
    pub objectives: u64,
    pub people: u64,
}

pub struct Overview {
    pub members: MemberCounts,
    pub stats: WorkspaceStats,
    pub backups_count: usize,
    pub mail_ready: bool,
    pub last_backup: Option<Timestamp>,
    pub failed_jobs: u64,
    pub active_jobs: u64,
    pub last_change: Option<Timestamp>,
}

/// ADMIN-B39: workspace telemetry, system health, and recent audit activity for the admin overview.
pub async fn overview() -> laravel::Result<Overview> {
    let members = actions::users::list().await?;
    let today = crate::support::tasks::today()?;
    let backup_rows = backups::rows(&backups::dir());
    let mail = actions::mail_settings::status().await?;

    let open_tasks = Task::query()
        .filter(Task::live() & Task::parent_id.is_null() & Task::status.ne(TaskStatus::Completed))
        .count()
        .await?;
    let overdue_tasks = Task::query()
        .filter(
            Task::live()
                & Task::parent_id.is_null()
                & Task::status.ne(TaskStatus::Completed)
                & Task::due_date.lt(today),
        )
        .count()
        .await?;
    let live_notes = Note::query()
        .filter(Note::live() & Note::archived_at.is_null())
        .count()
        .await?;
    let archived_notes = Note::query()
        .filter(Note::live() & Note::archived_at.is_not_null())
        .count()
        .await?;
    let active_committees = Committee::query()
        .filter(Committee::live() & Committee::status.eq(CommitteeStatus::Active))
        .count()
        .await?;
    let total_committees = Committee::query().filter(Committee::live()).count().await?;
    let live_kpis = Kpi::query().filter(Kpi::live()).count().await?;
    let objectives = Objective::query().filter(Objective::live()).count().await?;
    let people = Person::query().filter(Person::live()).count().await?;

    Ok(Overview {
        members: MemberCounts {
            active: members.iter().filter(|member| member.is_active).count(),
            admins: members
                .iter()
                .filter(|member| member.is_active && member.role == Role::Admin)
                .count(),
        },
        stats: WorkspaceStats {
            open_tasks,
            overdue_tasks,
            live_notes,
            archived_notes,
            active_committees,
            total_committees,
            live_kpis,
            objectives,
            people,
        },
        backups_count: backup_rows.len(),
        mail_ready: mail.source != "none",
        last_backup: backup_rows.first().map(|backup| backup.created_at),
        failed_jobs: actions::jobs::failed_count().await?,
        active_jobs: QueuedJob::query().count().await?,
        last_change: audit::last_change().await?,
    })
}
