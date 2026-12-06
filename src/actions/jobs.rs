use std::collections::HashMap;

use laravel::process;
use laravel::str::Uuid;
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
    /// `queued`, `running`, `failed`, or `completed`.
    pub state: &'static str,
    pub at: Timestamp,
    pub queue: Option<String>,
    pub attempts: Option<i64>,
    pub duration_ms: Option<u64>,
    pub actor: Option<String>,
    pub error: Option<String>,
    pub meta: Option<Value>,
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

/// ADMIN-B15: what is waiting or running now, what failed in the last seven days, and completed
/// background job runs from the audit log (newest first, paginated with "Show more").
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
    let completed = AuditEntry::query()
        .filter(
            AuditEntry::action.is_in(["backup.created", "trash.purged"])
                & AuditEntry::created_at.gt(laravel::now() - 30.days()),
        )
        .order_by(AuditEntry::id.desc())
        .limit(200)
        .get()
        .await?;

    let actor_ids: Vec<Uuid> = completed.iter().filter_map(|entry| entry.actor_id).collect();
    let actors: HashMap<Uuid, String> = if actor_ids.is_empty() {
        HashMap::new()
    } else {
        User::query()
            .filter(User::id.is_in(actor_ids))
            .get()
            .await?
            .into_iter()
            .map(|user| (user.id, user.name))
            .collect()
    };

    let mut history: Vec<JobRow> = failed
        .into_iter()
        .map(|job| {
            let first_line = job.error.lines().next().map(str::to_owned);
            let meta = json!({
                "job_id": job.job_id,
                "connection": job.connection,
                "queue": job.queue,
                "error": job.error,
            });

            JobRow {
                kind: kind(&job.payload),
                id: job.job_id,
                state: "failed",
                at: job.failed_at,
                queue: Some(job.queue),
                attempts: None,
                duration_ms: None,
                actor: None,
                // The first line says what failed; the full trace lives in `meta`.
                error: first_line,
                meta: Some(meta),
            }
        })
        .chain(completed.into_iter().map(|entry| {
            let duration_ms = entry
                .details
                .as_ref()
                .and_then(|details| details.get("duration_ms"))
                .and_then(Value::as_u64);
            let actor = entry.actor_id.and_then(|id| actors.get(&id).cloned());

            JobRow {
                id: entry.id.to_string(),
                kind: match entry.action.as_str() {
                    "backup.created" => "CreateBackup".to_owned(),
                    "trash.purged" => "PurgeTrash".to_owned(),
                    other => other.to_owned(),
                },
                state: "completed",
                at: entry.created_at,
                queue: Some("default".to_owned()),
                attempts: None,
                duration_ms,
                actor,
                error: None,
                meta: entry.details,
            }
        }))
        .collect();

    history.sort_by_key(|row| std::cmp::Reverse(row.at));

    Ok(waiting
        .into_iter()
        .map(|job| {
            let meta = json!({
                "id": job.id,
                "queue": job.queue,
                "attempts": job.attempts,
                "available_at": job.available_at,
                "reserved_at": job.reserved_at,
            });

            JobRow {
                id: job.id.to_string(),
                kind: kind(&job.payload),
                state: if job.reserved_at.is_some() { "running" } else { "queued" },
                at: job.created_at,
                queue: Some(job.queue),
                attempts: Some(job.attempts),
                duration_ms: None,
                actor: None,
                error: None,
                meta: Some(meta),
            }
        })
        .chain(history)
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
