use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// One line of the audit log: who did what to which record, and why when they said (EP-B36d).
#[model(table = "audit_log")]
pub struct AuditEntry {
    pub id: Uuid,
    pub actor_id: Option<Uuid>,
    pub action: String,
    pub subject_id: Uuid,
    pub reason: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
