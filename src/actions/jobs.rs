use laravel::process;
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::audit;
use crate::models::{AuditEntry, FailedJob, QueuedJob, User};

/// ADMIN-B15: a background job as the page lists it.
#[derive(Debug, Serialize)]
pub struct JobRow {
    /// The queue's own id: a number for a waiting job, the job's id for a failed one.
    pub id: String,
    pub kind: String,
    /// `queued`, `running` or `failed`.
    pub state: &'static str,
    pub attempts: i64,
    pub at: Timestamp,
    pub error: Option<String>,
}

/// What the queue calls the job: its display name, else the last part of its type's path.
fn kind(payload: &str) -> String {
    let payload: Value = serde_json::from_str(payload).unwrap_or_default();
    let name = payload["display_name"]
        .as_str()
        .or(payload["job"].as_str())
        .unwrap_or("job");

    name.rsplit("::").next().unwrap_or(name).to_owned()
}

/// ADMIN-B15: what is waiting or running now, and what failed in the last seven days.
/// shortcut: the framework's queue keeps no record of a job that succeeded, so "done" jobs are not listed.
pub async fn list() -> laravel::Result<Vec<JobRow>> {
    let waiting = QueuedJob::query()
        .order_by(QueuedJob::id.desc())
        .limit(200)
        .get()
        .await?;
    let failed = FailedJob::query()
        .filter(FailedJob::failed_at.gt(laravel::now() - 7.days()))
        .order_by(FailedJob::id.desc())
        .limit(200)
        .get()
        .await?;

    Ok(waiting
        .into_iter()
        .map(|job| JobRow {
            id: job.id.to_string(),
            kind: kind(&job.payload),
            state: if job.reserved_at.is_some() { "running" } else { "queued" },
            attempts: job.attempts,
            at: job.created_at,
            error: None,
        })
        .chain(failed.into_iter().map(|job| JobRow {
            kind: kind(&job.payload),
            id: job.job_id,
            state: "failed",
            attempts: 0,
            at: job.failed_at,
            // The first line says what failed; the rest is a trace no page needs.
            error: job.error.lines().next().map(str::to_owned),
        }))
        .collect())
}

pub async fn failed_count() -> laravel::Result<u64> {
    FailedJob::query()
        .filter(FailedJob::failed_at.gt(laravel::now() - 7.days()))
        .count()
        .await
}

/// ADMIN-B15: puts a failed job back on its queue with the same payload, through the framework's
/// own `queue:retry`. `false` when no such job failed.
pub async fn retry(actor: &User, job_id: &str) -> laravel::Result<bool> {
    if !FailedJob::query().filter(FailedJob::job_id.eq(job_id)).exists().await? {
        return Ok(false);
    }

    let program = std::env::current_exe()?.to_string_lossy().into_owned();

    process::run([program.as_str(), "queue:retry", job_id])
        .await?
        .ensure_successful()?;
    audit::record_change(
        Some(actor),
        "job.retried",
        AuditEntry::WORKSPACE,
        json!({ "id": job_id }),
    )
    .await?;

    Ok(true)
}

/// ADMIN-B15: takes a waiting job off the queue. One a worker already runs is not interrupted.
pub async fn cancel(actor: &User, id: i64) -> laravel::Result<bool> {
    let cancelled = QueuedJob::query()
        .filter(QueuedJob::id.eq(id) & QueuedJob::reserved_at.is_null())
        .delete()
        .await?;

    if cancelled == 1 {
        audit::record_change(Some(actor), "job.cancelled", AuditEntry::WORKSPACE, json!({ "id": id })).await?;
    }

    Ok(cancelled == 1)
}
