use std::collections::HashMap;

use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{AuditEntry, User};

const HISTORY: usize = 30;

#[derive(Debug, Serialize)]
pub struct Activity {
    pub action: String,
    pub actor: Option<String>,
    pub at: Timestamp,
    pub about: Option<String>,
}

pub struct Part {
    pub id: Uuid,
    pub name: String,
    pub added_at: Timestamp,
    pub added_by: Option<Uuid>,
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

pub async fn history(
    subject: Uuid,
    since: Timestamp,
    part_kind: &str,
    parts: Vec<Part>,
) -> laravel::Result<Vec<Activity>> {
    let subjects: Vec<Uuid> = parts.iter().map(|part| part.id).chain([subject]).collect();
    let entries = AuditEntry::query()
        .filter(AuditEntry::subject_id.is_in(&subjects))
        .order_by(AuditEntry::id.desc())
        // shortcut: repeats are merged after this limit, so 500 saves of one field in a row hide what is older; page then.
        .limit(500)
        .get()
        .await?;

    let actors: Vec<Uuid> = entries
        .iter()
        .filter_map(|entry| entry.actor_id)
        .chain(parts.iter().filter_map(|part| part.added_by))
        .collect();
    let names: HashMap<Uuid, String> = User::query()
        .filter(User::id.is_in(&actors))
        .get()
        .await?
        .into_iter()
        .map(|user| (user.id, user.name))
        .collect();
    let name_of = |id: Option<Uuid>| id.and_then(|id| names.get(&id).cloned());
    let part_names: HashMap<Uuid, &str> = parts.iter().map(|part| (part.id, part.name.as_str())).collect();

    let mut all: Vec<Activity> = entries
        .into_iter()
        .map(|entry| {
            let about = part_names.get(&entry.subject_id).map(|name| (*name).to_owned());
            let verb = entry.action.rsplit('.').next().unwrap_or_default();

            Activity {
                action: if about.is_some() {
                    format!("{part_kind}.{verb}")
                } else {
                    entry.action
                },
                actor: name_of(entry.actor_id),
                at: entry.created_at,
                about,
            }
        })
        .collect();

    // Making a record writes no audit entry, so a part's arrival is read from the part itself.
    all.extend(parts.iter().map(|part| Activity {
        action: format!("{part_kind}.added"),
        actor: name_of(part.added_by),
        at: part.added_at,
        about: Some(part.name.clone()),
    }));
    // A part that is older than the record joined it later (tasks grouped under a new one): what
    // was done to it before then is its own history, not the record's.
    all.retain(|activity| activity.about.is_none() || activity.at >= since);
    all.sort_by_key(|activity| std::cmp::Reverse(activity.at));

    let mut history: Vec<Activity> = Vec::new();

    for activity in all {
        let repeats = history.last().is_some_and(|last| {
            last.action == activity.action && last.actor == activity.actor && last.about == activity.about
        });

        // A field saved ten times in a row is one edit to the reader...
        if !repeats {
            history.push(activity);
        }
    }

    history.truncate(HISTORY);

    Ok(history)
}
