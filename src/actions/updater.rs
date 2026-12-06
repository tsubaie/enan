//! ADMIN-B57: app-side actions for reading the updater's status and leaving requests for it.
//! The Docker daemon itself lives in `crate::services::updater`.

use std::path::PathBuf;

use crate::actions::audit;
use crate::config::services::Operations;
use crate::models::{AuditEntry, User};
use crate::support::updater::{Command, Status, Store};

/// Where the app and the updater meet: `storage/app/updater` by default.
pub fn dir() -> PathBuf {
    PathBuf::from(&laravel::config().section::<Operations>().updater_dir)
}

/// ADMIN-B56: what the updater last reported; `None` where no updater runs.
pub fn status() -> Option<Status> {
    Store { dir: dir() }.status()
}

/// ADMIN-B58: a new release waits for Install now.
pub fn announced() -> bool {
    status().is_some_and(|status| status.state == "available")
}

/// ADMIN-B57: Install now names the image the administrator saw.
#[laravel::input]
#[validate(authenticated)]
pub struct InstallUpdate {
    #[validate(required, max_length(200))]
    pub id: String,
}

/// ADMIN-B57: leaves Check now or Install now for the updater, and records who asked.
pub async fn ask(actor: &User, command: Command) -> laravel::Result<()> {
    let action = match &command {
        Command::Check => "updater.update_check",
        Command::Install { .. } => "updater.update_install",
    };
    let about = match &command {
        Command::Check => serde_json::json!({}),
        Command::Install { id } => serde_json::json!({ "id": id }),
    };

    Store { dir: dir() }.ask(&command)?;
    audit::record_change(Some(actor), action, AuditEntry::WORKSPACE, about).await
}
