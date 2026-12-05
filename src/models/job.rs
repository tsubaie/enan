use laravel::auth::policy;
use laravel::model::model;
use laravel::time::Timestamp;

use crate::models::User;

/// ADMIN-B15: a job the database queue holds: waiting, or reserved by a worker that is running it.
#[model(table = "jobs")]
pub struct QueuedJob {
    pub id: i64,
    pub queue: String,
    #[serde(skip)]
    pub payload: String,
    pub attempts: i64,
    pub reserved_at: Option<Timestamp>,
    pub available_at: Timestamp,
    pub created_at: Timestamp,
}

/// ADMIN-B15: a job that failed for good, as the framework records it.
#[model(table = "failed_jobs")]
pub struct FailedJob {
    pub id: i64,
    pub job_id: String,
    pub connection: String,
    pub queue: String,
    #[serde(skip)]
    pub payload: String,
    pub error: String,
    pub failed_at: Timestamp,
}

/// ADMIN-B15: administrators only.
pub struct JobPolicy;

#[policy]
impl JobPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin()
    }

    pub fn retry(user: &User) -> bool {
        user.is_admin()
    }

    pub fn cancel(user: &User) -> bool {
        user.is_admin()
    }
}
