use std::collections::HashMap;

use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{AuditEntry, User};

const HISTORY: usize = 10;

#[derive(Debug, Serialize)]
pub struct Activity {
    pub action: String,
    pub actor: Option<String>,
    pub at: Timestamp,
}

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

pub async fn history(subject: Uuid) -> laravel::Result<Vec<Activity>> {
    let entries = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(subject))
        .order_by(AuditEntry::id.desc())
        .limit(50)
        .get()
        .await?;

    if entries.is_empty() {
        return Ok(Vec::new());
    }

    let actors: Vec<Uuid> = entries.iter().filter_map(|entry| entry.actor_id).collect();
    let names: HashMap<Uuid, String> = User::query()
        .filter(User::id.is_in(&actors))
        .get()
        .await?
        .into_iter()
        .map(|user| (user.id, user.name))
        .collect();

    let mut history: Vec<Activity> = Vec::new();

    for entry in entries {
        let actor = entry.actor_id.and_then(|id| names.get(&id).cloned());
        let repeats = history
            .last()
            .is_some_and(|last| last.action == entry.action && last.actor == actor);

        // A field saved ten times in a row is one edit to the reader...
        if !repeats {
            history.push(Activity {
                action: entry.action,
                actor,
                at: entry.created_at,
            });
        }
    }

    history.truncate(HISTORY);

    Ok(history)
}
