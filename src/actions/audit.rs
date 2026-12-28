use std::collections::HashMap;

use laravel::context;
use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::models::{AuditEntry, Committee, Objective, Person, User};

const HISTORY: usize = 30;

#[derive(Debug, Serialize)]
pub struct Activity {
    pub action: String,
    pub actor: Option<String>,
    pub at: Timestamp,
    pub about: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<serde_json::Value>,
}

/// Before/after values for one audited field (`{ "from": ..., "to": ... }`).
#[derive(Debug, Clone, Serialize)]
pub struct FieldDiff {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// Structured builder for audit `details` payloads (`{ "name"?, "changes": { field: { from, to } } }`).
#[derive(Debug, Default)]
pub struct Changes {
    name: Option<String>,
    fields: serde_json::Map<String, serde_json::Value>,
}

impl Changes {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn named(mut self, name: impl Into<String>) -> Self {
        let clipped = clip(&name.into());

        if !clipped.is_empty() {
            self.name = Some(clipped);
        }

        self
    }

    pub fn diff(mut self, field: &str, from: Option<String>, to: Option<String>) -> Self {
        let from = from.map(|value| clip(&value)).filter(|value| !value.is_empty());
        let to = to.map(|value| clip(&value)).filter(|value| !value.is_empty());

        if from != to {
            self.fields.insert(
                field.to_owned(),
                serde_json::to_value(FieldDiff { from, to }).unwrap_or_default(),
            );
        }

        self
    }

    pub fn added(self, field: &str, to: Option<String>) -> Self {
        self.diff(field, None, to)
    }

    pub fn removed(self, field: &str, from: Option<String>) -> Self {
        self.diff(field, from, None)
    }

    pub fn into_details(self) -> serde_json::Value {
        let mut map = serde_json::Map::new();

        if let Some(name) = self.name {
            map.insert("name".to_owned(), serde_json::Value::String(name));
        }
        if !self.fields.is_empty() {
            map.insert("changes".to_owned(), serde_json::Value::Object(self.fields));
        }

        serde_json::Value::Object(map)
    }
}

fn clip(value: &str) -> String {
    let trimmed = value.trim();
    let mut chars = trimmed.chars();
    let head: String = chars.by_ref().take(120).collect();

    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

pub struct Part {
    pub id: Uuid,
    pub name: String,
    pub added_at: Timestamp,
    pub added_by: Option<Uuid>,
}

/// MCP-B21: the context value that names the connected app a request came through.
pub const VIA: &str = "audit.via";

async fn write(
    actor_id: Option<Uuid>,
    action: &str,
    subject: Uuid,
    reason: Option<String>,
    details: Option<serde_json::Value>,
) -> laravel::Result<()> {
    create!(AuditEntry {
        actor_id: actor_id,
        action: action,
        subject_id: subject,
        reason: reason,
        details: details,
        via: context::get_hidden::<String>(VIA),
    })
    .await?;

    Ok(())
}

pub async fn record(actor: &User, action: &str, subject: Uuid, reason: Option<String>) -> laravel::Result<()> {
    write(Some(actor.id), action, subject, reason, None).await
}

/// ADMIN-B71: an entry that keeps what was written, and one made by nobody (a sign-in that failed, the nightly purge).
pub async fn record_change(
    actor: Option<&User>,
    action: &str,
    subject: Uuid,
    details: serde_json::Value,
) -> laravel::Result<()> {
    write(actor.map(|actor| actor.id), action, subject, None, Some(details)).await
}

pub fn label<T: Serialize>(value: &T) -> Option<String> {
    match serde_json::to_value(value).ok()? {
        serde_json::Value::String(text) => Some(text),
        serde_json::Value::Bool(flag) => Some(flag.to_string()),
        serde_json::Value::Number(num) => Some(num.to_string()),
        _ => None,
    }
}

pub async fn committee_name(id: Option<Uuid>) -> laravel::Result<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    Ok(Committee::query()
        .filter(Committee::id.eq(id))
        .first()
        .await?
        .map(|c| c.name))
}

pub async fn person_name(id: Option<Uuid>) -> laravel::Result<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    Ok(Person::query()
        .filter(Person::id.eq(id))
        .first()
        .await?
        .map(|p| p.full_name))
}

pub async fn objective_name(id: Option<Uuid>) -> laravel::Result<Option<String>> {
    let Some(id) = id else { return Ok(None) };
    Ok(Objective::query()
        .filter(Objective::id.eq(id))
        .first()
        .await?
        .map(|o| o.name))
}

pub async fn record_diff(actor: &User, action: &str, subject: Uuid, changes: Changes) -> laravel::Result<()> {
    record_diff_with_reason(actor, action, subject, None, changes).await
}

pub async fn record_diff_with_reason(
    actor: &User,
    action: &str,
    subject: Uuid,
    reason: Option<String>,
    changes: Changes,
) -> laravel::Result<()> {
    write(Some(actor.id), action, subject, reason, Some(changes.into_details())).await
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
            let changes = entry
                .details
                .as_ref()
                .and_then(|details| details.get("changes"))
                .cloned();

            Activity {
                action: if about.is_some() {
                    format!("{part_kind}.{verb}")
                } else {
                    entry.action
                },
                actor: name_of(entry.actor_id),
                at: entry.created_at,
                about,
                changes,
            }
        })
        .collect();

    // Making a record writes no audit entry, so a part's arrival is read from the part itself.
    all.extend(parts.iter().map(|part| Activity {
        action: format!("{part_kind}.added"),
        actor: name_of(part.added_by),
        at: part.added_at,
        about: Some(part.name.clone()),
        changes: None,
    }));
    // A part that is older than the record joined it later (tasks grouped under a new one): what
    // was done to it before then is its own history, not the record's.
    all.retain(|activity| activity.about.is_none() || activity.at >= since);
    all.sort_by_key(|activity| std::cmp::Reverse(activity.at));

    let mut history: Vec<Activity> = Vec::new();

    for activity in all {
        if let Some(last) = history.last_mut().filter(|last| {
            last.action == activity.action && last.actor == activity.actor && last.about == activity.about
        }) {
            // A field saved repeatedly in a row is one edit to the reader: fold the older `from`
            // value into the newer diff so the net change is preserved.
            if let (Some(serde_json::Value::Object(newer)), Some(serde_json::Value::Object(older))) =
                (&mut last.changes, &activity.changes)
            {
                for (field, old_diff) in older {
                    if let (Some(serde_json::Value::Object(new_diff)), Some(old_from)) =
                        (newer.get_mut(field), old_diff.get("from"))
                    {
                        new_diff.insert("from".to_owned(), old_from.clone());
                    }
                }
            }
            continue;
        }

        history.push(activity);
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
    /// MCP-B21: the connected app the change came through.
    pub via: Option<String>,
    pub at: Timestamp,
    pub reason: Option<String>,
    pub details: Option<serde_json::Value>,
}

/// ADMIN-B16, ADMIN-B73: what the log is narrowed to. The narrowings combine.
#[derive(Default)]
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
    (
        "settings",
        &["setting", "mail_settings", "google_settings", "ai_settings", "ai_runs"],
    ),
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
            "tested",
            "reconciled",
            "enabled",
            "disabled",
            "regenerated",
        ],
    ),
];

/// How many entries the log sends at first, and how many more each "Show more" adds.
pub const PAGE: u64 = 100;

/// ADMIN-B16: the newest entries the filter leaves, with who made each, and whether older ones remain.
pub async fn entries(filter: &EntryFilter, zone: &str) -> laravel::Result<(Vec<Entry>, bool)> {
    // shortcut: a longer list is sent whole again, capped at 5000; narrow by day to read past that.
    let limit = filter.limit.unwrap_or(PAGE).clamp(PAGE, 5000);

    let mut query = AuditEntry::query();

    let prefixes = KINDS.iter().find(|(kind, _)| Some(*kind) == filter.kind.as_deref());

    query = match prefixes.and_then(|(_, prefixes)| {
        laravel::db::any_present(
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
    {
        query = query.filter(laravel::db::any_present(
            words.1.iter().map(|word| AuditEntry::action.like(format!("%{word}"))),
        ));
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
        .with(AuditEntry::actor)
        .get()
        .await?;
    let more = entries.len() as u64 > limit;

    entries.truncate(usize::try_from(limit).unwrap_or(usize::MAX));

    let entries = entries
        .into_iter()
        .map(|entry| Entry {
            id: entry.id,
            actor: entry
                .actor
                .try_loaded()
                .and_then(Option::as_ref)
                .map(|user| user.name.clone()),
            via: entry.via,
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
