//! ADMIN-B57: app-side actions for reading the updater's status and leaving requests for it.
//! The Docker daemon itself lives in `crate::services::updater`.

use std::path::PathBuf;

use crate::actions::audit;
use crate::config::services::Operations;
use crate::models::{AuditEntry, User};
use crate::support::markdown;
use crate::support::updater::{Command, Image, Status, Store, UpdateEvent};

/// Where the app and the updater meet: `storage/app/updater` by default.
pub fn dir() -> PathBuf {
    PathBuf::from(&laravel::config().section::<Operations>().updater_dir)
}

/// ADMIN-B56: what the updater last reported; `None` where no updater runs.
pub fn status() -> Option<Status> {
    Store { dir: dir() }.status()
}

/// ADMIN-B79: the status as the page reads it: notes about the announced image only, as safe HTML.
pub fn shown() -> Option<Status> {
    let mut status = status()?;
    let about_these = status.release_notes.take().filter(|notes| {
        matches!((&status.running, &status.candidate), (Some(running), Some(candidate)) if notes.is_about(running, candidate))
    });

    status.release_notes = about_these.map(|mut notes| {
        for release in &mut notes.releases {
            let body = std::mem::take(&mut release.body);
            release.html = Some(markdown::render(&body, &[]));
        }
        notes
    });

    Some(status)
}

/// ADMIN-B58: a new release waits for Install now.
pub fn announced() -> bool {
    status().is_some_and(|status| status.state == "available")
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

/// Install requests and verified outcomes are separate events. A request can be superseded
/// before the updater starts, so matching on a version alone would be misleading.
pub async fn history() -> laravel::Result<Vec<UpdateEvent>> {
    let mut events = Store { dir: dir() }.history();
    let requests = AuditEntry::query()
        .filter(AuditEntry::action.eq("updater.update_install"))
        .with(AuditEntry::actor)
        .order_by(AuditEntry::id.desc())
        .get()
        .await?;

    for entry in requests {
        let image = entry
            .details
            .as_ref()
            .and_then(|details| details["id"].as_str())
            .map(|id| Image {
                id: id.to_owned(),
                ..Image::default()
            });
        events.push(UpdateEvent {
            at: entry.created_at,
            event: "requested".to_owned(),
            image,
            actor: entry
                .actor
                .try_loaded()
                .and_then(Option::as_ref)
                .map(|user| user.name.clone()),
        });
    }
    events.sort_by_key(|event| std::cmp::Reverse(event.at));

    Ok(events)
}
