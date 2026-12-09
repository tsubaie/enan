use laravel::process;
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::audit;
use crate::models::{AuditEntry, FailedJob, User};

/// ADMIN-B15: a background job as the page lists it.
#[derive(Debug, Serialize)]
pub struct JobRow {
    /// The job's id for a failed one, the audit entry's for a completed run.
    pub id: String,
    pub kind: String,
    /// `failed` or `completed`.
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

/// ADMIN-B15: how many jobs the default connection's queue holds, by state.
#[derive(Debug, Serialize)]
pub struct QueueCounts {
    pub pending: u64,
    pub delayed: u64,
    pub running: u64,
}

/// ADMIN-B15: `None` when the queue's driver cannot count its jobs.
pub async fn counts() -> laravel::Result<Option<QueueCounts>> {
    let config = laravel::config();
    let connection = &config.queue.default;
    let Some(queue) = config.queue.connections.get(connection).map(|config| config.queue()) else {
        return Ok(None);
    };

    Ok(laravel::queue::manager()
        .sizes(connection, queue)
        .await?
        .map(|sizes| QueueCounts {
            pending: sizes.pending,
            delayed: sizes.delayed,
            running: sizes.reserved,
        }))
}

/// ADMIN-B15: what failed in the last seven days, and completed background job runs from the audit
/// log (newest first, paginated with "Show more").
pub async fn list() -> laravel::Result<Vec<JobRow>> {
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
        .with(AuditEntry::actor)
        .get()
        .await?;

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
            let actor = entry
                .actor
                .try_loaded()
                .and_then(Option::as_ref)
                .map(|user| user.name.clone());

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

    Ok(history)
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
