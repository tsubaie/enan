use laravel::task;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::actions::{self, audit, backups};
use crate::models::{Committee, CommitteeStatus, Kpi, Note, Objective, Person, Role, Task};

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
    let today = crate::support::tasks::today()?;
    let overdue_before = crate::support::tasks::overdue_before(today, crate::support::tasks::past_cutoff()?);
    let backup_rows = backups::rows(&backups::dir());

    let (members, mail, open_tasks, overdue_tasks, live_notes) = task::try_join!(
        actions::users::list(),
        actions::mail_settings::status(),
        Task::query().filter(Task::open() & Task::top_level()).count(),
        Task::query()
            .filter(Task::open() & Task::top_level() & Task::due_date.lt(overdue_before))
            .count(),
        Note::query().filter(Note::live() & Note::archived_at.is_null()).count(),
    )?;

    let (archived_notes, active_committees, total_committees, live_kpis, objectives) = task::try_join!(
        Note::query()
            .filter(Note::live() & Note::archived_at.is_not_null())
            .count(),
        Committee::query()
            .filter(Committee::live() & Committee::status.eq(CommitteeStatus::Active))
            .count(),
        Committee::query().filter(Committee::live()).count(),
        Kpi::query().filter(Kpi::live()).count(),
        Objective::query().filter(Objective::live()).count(),
    )?;

    let (people, failed_jobs, queue, last_change) = task::try_join!(
        Person::query().filter(Person::live()).count(),
        actions::jobs::failed_count(),
        actions::jobs::counts(),
        audit::last_change(),
    )?;
    let active_jobs = queue.map_or(0, |queue| queue.pending + queue.delayed + queue.running);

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
        failed_jobs,
        active_jobs,
        last_change,
    })
}
