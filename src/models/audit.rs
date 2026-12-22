use laravel::auth::policy;
use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::User;

#[model(table = "audit_log")]
pub struct AuditEntry {
    pub id: Uuid,
    pub actor_id: Option<Uuid>,
    pub action: String,
    pub subject_id: Uuid,
    pub reason: Option<String>,
    /// ADMIN-B71: what the change wrote, for the entries that record it. Never a secret.
    pub details: Option<serde_json::Value>,
    /// MCP-B21: the connected app the member made the change through, by the name it gave itself.
    pub via: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "actor_id")]
    pub actor: BelongsTo<Option<User>>,
}

impl AuditEntry {
    /// The subject of an entry about the workspace itself (a setting, the mail server), which has no record of its own.
    pub const WORKSPACE: Uuid = Uuid::nil();
}

/// ADMIN-B16: only an administrator reads the audit log.
pub struct AuditEntryPolicy;

#[policy]
impl AuditEntryPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin()
    }
}
