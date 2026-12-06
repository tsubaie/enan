use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::actions::backups;
use crate::models::{
    Committee, CommitteeStatus, Kpi, Note, Objective, Person, QueuedJob, Role, Task, TaskStatus, User, UserPolicy,
};
use crate::support::locale::Locale;

/// ADMIN-B39: the admin command center — workspace telemetry, system health, and recent audit activity.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(UserPolicy::view_any, ()).await?;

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

    Ok(inertia::render(
        "admin/Overview",
        props! {
            members => serde_json::json!({
                "active": members.iter().filter(|member| member.is_active).count(),
                "admins": members
                    .iter()
                    .filter(|member| member.is_active && member.role == Role::Admin)
                    .count(),
            }),
            stats => serde_json::json!({
                "open_tasks": open_tasks,
                "overdue_tasks": overdue_tasks,
                "live_notes": live_notes,
                "archived_notes": archived_notes,
                "active_committees": active_committees,
                "total_committees": total_committees,
                "live_kpis": live_kpis,
                "objectives": objectives,
                "people": people,
            }),
            backups_count => backup_rows.len(),
            mail_ready => mail.source != "none",
            last_backup => backup_rows.first().map(|backup| backup.created_at),
            failed_jobs => actions::jobs::failed_count().await?,
            active_jobs => QueuedJob::query().count().await?,
            last_change => actions::audit::last_change().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "errors", "tasks", "committees", "notes", "kpis"]),
        },
    ))
}
