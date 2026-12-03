use laravel::model::create;
use laravel::str::Uuid;

use crate::models::{AuditEntry, User};

/// EP-B36d: one line of the audit log, written inside the transaction of the change it describes
/// so the two commit or fail together. `action` is the kind of record, then what happened to it,
/// as in `task.deleted` (ADR 0085). Every module records through here, so the log has one shape.
pub async fn record(actor: &User, action: &str, subject: Uuid, reason: Option<String>) -> laravel::Result<()> {
    create!(AuditEntry {
        actor_id: actor.id,
        action: action,
        subject_id: subject,
        reason: reason,
    })
    .await?;

    Ok(())
}
