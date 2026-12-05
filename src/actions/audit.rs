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

/// ADMIN-B71: an entry that keeps what was written, and one made by nobody (a sign-in that failed, the nightly purge).
pub async fn record_change(
    actor: Option<&User>,
    action: &str,
    subject: Uuid,
    details: serde_json::Value,
) -> laravel::Result<()> {
    create!(AuditEntry {
        actor_id: actor.map(|actor| actor.id),
        action: action,
        subject_id: subject,
        details: details,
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

/// ADMIN-B16: an entry as the audit log shows it.
#[derive(Debug, Serialize)]
pub struct Entry {
    pub id: Uuid,
    pub action: String,
    pub actor: Option<String>,
    pub at: Timestamp,
    pub reason: Option<String>,
    pub details: Option<serde_json::Value>,
}

/// ADMIN-B16, ADMIN-B73: what the log is narrowed to. The narrowings combine.
#[laravel::query]
pub struct EntryFilter {
    /// One of `KINDS`' names; without it everything but sign-ins is shown.
    pub kind: Option<String>,
    /// `added`, `changed` or `removed`.
    pub change: Option<String>,
    pub from: Option<laravel::time::civil::Date>,
    pub to: Option<laravel::time::civil::Date>,
    /// How many entries to send: "Show more" asks for the next hundred once it has shown them all.
    pub limit: Option<u64>,
}

/// ADMIN-B72: the kinds the log can be narrowed to, each by the first part of its actions.
pub const KINDS: &[(&str, &[&str])] = &[
    ("sign_in", &["session"]),
    ("tasks", &["task"]),
    ("notes", &["note"]),
    ("people", &["person"]),
    ("committees", &["committee"]),
    ("kpis", &["kpi", "objective"]),
    ("users", &["user"]),
    ("settings", &["setting", "mail_settings"]),
    ("ai", &["ai_credentials"]),
    ("maintenance", &["backup", "export", "job", "trash"]),
];

/// ADMIN-B73: the words an action ends in (`task.deleted`, `task.title_changed`), by what it did.
pub const CHANGES: &[(&str, &[&str])] = &[
    ("removed", &["deleted", "removed", "purged", "cancelled"]),
    ("added", &["created", "saved", "added"]),
    (
        "changed",
        &[
            "updated",
            "changed",
            "restored",
            "archived",
            "completed",
            "undone",
            "reopened",
            "grouped",
            "promoted",
            "reordered",
            "linked",
            "reset",
            "recovered",
            "retried",
        ],
    ),
];

fn any_of(conditions: impl Iterator<Item = laravel::db::Condition>) -> Option<laravel::db::Condition> {
    conditions.reduce(|all, one| all | one)
}

/// How many entries the log sends at first, and how many more each "Show more" adds.
pub const PAGE: u64 = 100;

/// ADMIN-B16: the newest entries the filter leaves, with who made each, and whether older ones remain.
pub async fn entries(filter: &EntryFilter, zone: &str) -> laravel::Result<(Vec<Entry>, bool)> {
    // shortcut: a longer list is sent whole again, capped at 5000; narrow by day to read past that.
    let limit = filter.limit.unwrap_or(PAGE).clamp(PAGE, 5000);

    let mut query = AuditEntry::query();

    let prefixes = KINDS.iter().find(|(kind, _)| Some(*kind) == filter.kind.as_deref());

    query = match prefixes.and_then(|(_, prefixes)| {
        any_of(
            prefixes
                .iter()
                .map(|prefix| AuditEntry::action.like(format!("{prefix}.%"))),
        )
    }) {
        Some(of_kind) => query.filter(of_kind),
        None => query.filter(!AuditEntry::action.like("session.%")),
    };

    if let Some(words) = CHANGES
        .iter()
        .find(|(change, _)| Some(*change) == filter.change.as_deref())
        && let Some(did) = any_of(words.1.iter().map(|word| AuditEntry::action.like(format!("%{word}"))))
    {
        query = query.filter(did);
    }
    // ADMIN-B73: both days included, counted in the workspace's time zone.
    if let Some(from) = filter.from {
        query = query.filter(AuditEntry::created_at.ge(from.at(0, 0, 0, 0).in_tz(zone)?.timestamp()));
    }
    if let Some(to) = filter.to {
        let after = to
            .saturating_add(laravel::time::ToSpan::days(1))
            .at(0, 0, 0, 0)
            .in_tz(zone)?;

        query = query.filter(AuditEntry::created_at.lt(after.timestamp()));
    }

    let mut entries = query
        .order_by(AuditEntry::created_at.desc())
        .order_by(AuditEntry::id.desc())
        .limit(limit + 1)
        .get()
        .await?;
    let more = entries.len() as u64 > limit;

    entries.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    let actors: Vec<Uuid> = entries.iter().filter_map(|entry| entry.actor_id).collect();
    let names: HashMap<Uuid, String> = User::query()
        .filter(User::id.is_in(&actors))
        .get()
        .await?
        .into_iter()
        .map(|user| (user.id, user.name))
        .collect();

    let entries = entries
        .into_iter()
        .map(|entry| Entry {
            id: entry.id,
            actor: entry.actor_id.and_then(|id| names.get(&id).cloned()),
            action: entry.action,
            at: entry.created_at,
            reason: entry.reason,
            details: entry.details,
        })
        .collect();

    Ok((entries, more))
}

/// ADMIN-B39: when the workspace was last changed by anyone.
pub async fn last_change() -> laravel::Result<Option<Timestamp>> {
    Ok(AuditEntry::query()
        .filter(!AuditEntry::action.like("session.%"))
        .order_by(AuditEntry::id.desc())
        .first()
        .await?
        .map(|entry| entry.created_at))
}
