use std::collections::BTreeMap;

use laravel::auth::policy;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

/// ADMIN-B12: a backup as its manifest describes it. The manifest names the folder it lies in, and
/// each file with its size and checksum, so a folder that is not a backup is never taken for one.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Backup {
    pub id: String,
    pub created_at: Timestamp,
    pub files: BTreeMap<String, BackupFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupFile {
    pub bytes: u64,
    pub sha256: String,
}

/// ADMIN-B12, ADMIN-B14: backups and exports hold everything, so they are an administrator's.
pub struct BackupPolicy;

#[policy]
impl BackupPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin()
    }

    pub fn create(user: &User) -> bool {
        user.is_admin()
    }

    pub fn download(user: &User) -> bool {
        user.is_admin()
    }

    pub fn delete(user: &User) -> bool {
        user.is_admin()
    }

    pub fn export(user: &User) -> bool {
        user.is_admin()
    }
}
