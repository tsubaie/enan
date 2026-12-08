use std::collections::HashMap;
use std::sync::RwLock;

use laravel::db;
use laravel::model::create;
use laravel::prelude::Dates;
use laravel::str::Uuid;
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::{audit, sign_in_methods};
use crate::models::{AuditEntry, Person, Setting, User};
use crate::support::settings::{USER_KEYS, WORKSPACE_KEYS, accept, default_of};

const CACHE_TTL_SECONDS: i64 = 30;
const MAX_CACHED_OWNERS: usize = 512;

type SettingMap = HashMap<String, Value>;

/// In-process per-application cache for workspace settings and member preferences.
/// Scoped to the `Application` container so each test gets an isolated cache, and invalidated
/// immediately on writes while expiring after 30 s so separate worker processes stay fresh.
pub struct SettingsCache {
    entries: RwLock<HashMap<String, (Timestamp, SettingMap)>>,
}

impl SettingsCache {
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
        }
    }

    fn get(&self, owner: &str) -> Option<HashMap<String, Value>> {
        let now = laravel::now().timestamp();
        let guard = self.entries.read().ok()?;
        let (expires_at, values) = guard.get(owner)?;

        (now < *expires_at).then(|| values.clone())
    }

    fn put(&self, owner: &str, values: HashMap<String, Value>) {
        let now = laravel::now();
        let now_ts = now.timestamp();
        let Ok(mut guard) = self.entries.write() else {
            return;
        };

        if guard.len() >= MAX_CACHED_OWNERS && !guard.contains_key(owner) {
            guard.retain(|_, (expires_at, _)| now_ts < *expires_at);
            if guard.len() >= MAX_CACHED_OWNERS {
                guard.clear();
            }
        }

        guard.insert(
            owner.to_owned(),
            (now.plus(CACHE_TTL_SECONDS.seconds()).timestamp(), values),
        );
    }

    pub fn forget(&self, owner: &str) {
        if let Ok(mut guard) = self.entries.write() {
            guard.remove(owner);
        }
    }
}

impl Default for SettingsCache {
    fn default() -> Self {
        Self::new()
    }
}

async fn load_owner(owner: &str) -> laravel::Result<HashMap<String, Value>> {
    let cache = laravel::resolve::<SettingsCache>().await?;

    if let Some(cached) = cache.get(owner) {
        return Ok(cached);
    }

    let rows = Setting::query().filter(Setting::owner.eq(owner)).get().await?;
    let map: HashMap<String, Value> = rows
        .into_iter()
        .filter_map(|row| Some((row.key.clone(), accept(&row.key, &row.value)?)))
        .collect();

    cache.put(owner, map.clone());

    Ok(map)
}

/// ADMIN-B07: a workspace setting as its editor shows it: what it is now and what it is by default.
#[derive(Debug, Serialize)]
pub struct SettingRow {
    pub key: &'static str,
    pub value: Value,
    pub default: Value,
}

/// Why a setting was not saved, as the page words it.
pub type Refused = &'static str;

pub async fn all() -> laravel::Result<Vec<SettingRow>> {
    let saved = Setting::query()
        .filter(Setting::owner.eq(Setting::WORKSPACE))
        .get()
        .await?;

    Ok(WORKSPACE_KEYS
        .iter()
        .filter_map(|key| {
            let default = default_of(key)?;
            let chosen = saved
                .iter()
                .find(|row| row.key == *key)
                .and_then(|row| accept(key, &row.value));

            Some(SettingRow {
                key,
                value: chosen.unwrap_or_else(|| default.clone()),
                default,
            })
        })
        .collect())
}

/// What every page needs: workspace saved values for `keys`, plus a member's own saved preferences.
/// Served from `SettingsCache` on warm requests so middleware avoids per-request DB round-trips.
pub async fn for_request(keys: &[&str], member: Option<&User>) -> laravel::Result<Vec<(String, Value)>> {
    let workspace = load_owner(Setting::WORKSPACE).await?;
    let mut pairs: Vec<(String, Value)> = keys
        .iter()
        .filter_map(|key| workspace.get(*key).map(|value| ((*key).to_owned(), value.clone())))
        .collect();

    if let Some(member) = member {
        let own = member.id.to_string();
        let prefs = load_owner(&own).await?;
        for &key in USER_KEYS {
            if let Some(value) = prefs.get(key) {
                pairs.push((key.to_owned(), value.clone()));
            }
        }
    }

    Ok(pairs)
}

/// The workspace's value for a key of the registry: what was saved, or the default when nothing
/// was, or when what was saved is no longer a value the key accepts.
pub async fn get(key: &str) -> laravel::Result<Value> {
    let workspace = load_owner(Setting::WORKSPACE).await?;

    Ok(workspace
        .get(key)
        .cloned()
        .or_else(|| default_of(key))
        .unwrap_or_default())
}

pub async fn text(key: &str) -> laravel::Result<String> {
    Ok(get(key).await?.as_str().unwrap_or_default().to_owned())
}

pub async fn whole(key: &str) -> laravel::Result<u64> {
    Ok(get(key).await?.as_u64().unwrap_or_default())
}

/// ADMIN-B07: validated against the registry, saved and audited as one change.
pub async fn update(actor: &User, key: &str, value: &Value) -> laravel::Result<Result<Value, Refused>> {
    if !WORKSPACE_KEYS.contains(&key) {
        return Ok(Err("unknown_key"));
    }
    let Some(value) = accept(key, value) else {
        return Ok(Err(if key == "kpis.status_thresholds" {
            "thresholds_order"
        } else {
            "invalid"
        }));
    };

    let saved = db::transaction(async |_| {
        // The principal names a person who exists and is not in the trash. Nothing reads it yet (ADMIN-B07).
        if key == "workspace.principal_person_id"
            && let Some(id) = value.as_str().and_then(|id| id.parse::<Uuid>().ok())
            && !Person::query()
                .filter(Person::live() & Person::id.eq(id))
                .exists()
                .await?
        {
            return Ok(Err("unknown_person"));
        }
        if key == "auth.sign_in_methods" && !sign_in_methods::can_choose(&value).await? {
            return Ok(Err("sign_in_method_unavailable"));
        }

        write(Some(actor), key, &value).await?;

        Ok(Ok(value))
    })
    .await?;

    if saved.is_ok() {
        laravel::resolve::<SettingsCache>().await?.forget(Setting::WORKSPACE);
    }

    Ok(saved)
}

/// Saves and audits without the registry's checks, for a caller that has made them (setup, recovery).
pub async fn write(actor: Option<&User>, key: &str, value: &Value) -> laravel::Result<()> {
    let previous = Setting::query()
        .filter(Setting::owner.eq(Setting::WORKSPACE) & Setting::key.eq(key))
        .first()
        .await?
        .map(|row| row.value);

    store(Setting::WORKSPACE, key, value, actor).await?;

    // A note vocabulary can be long, so the log names it without copying it.
    let details = if key.starts_with("notes.") {
        json!({ "key": key })
    } else {
        let diff = audit::Changes::new().diff(key, previous.as_ref().and_then(audit::label), audit::label(value));
        let mut map = diff.into_details();
        if let Some(obj) = map.as_object_mut() {
            obj.insert("key".to_owned(), json!(key));
            obj.insert("value".to_owned(), value.clone());
        }
        map
    };

    audit::record_change(actor, "setting.updated", AuditEntry::WORKSPACE, details).await
}

/// ACCT-B04: a member's own value for one of their preferences, when they chose one.
pub async fn preferences(user: &User) -> laravel::Result<Vec<(String, Value)>> {
    Ok(Setting::query()
        .filter(Setting::owner.eq(user.id.to_string()))
        .get()
        .await?
        .into_iter()
        .filter(|row| accept(&row.key, &row.value).is_some())
        .map(|row| (row.key, row.value))
        .collect())
}

/// ACCT-I03: `None` clears the row instead of copying the workspace's value, so a later change to
/// the workspace still reaches the member.
pub async fn set_preference(user: &User, key: &str, value: Option<&Value>) -> laravel::Result<Result<(), Refused>> {
    if !USER_KEYS.contains(&key) {
        return Ok(Err("unknown_key"));
    }
    let owner = user.id.to_string();

    let Some(value) = value else {
        Setting::query()
            .filter(Setting::key.eq(key) & Setting::owner.eq(&owner))
            .delete()
            .await?;
        laravel::resolve::<SettingsCache>().await?.forget(&owner);

        return Ok(Ok(()));
    };
    let Some(value) = accept(key, value) else {
        return Ok(Err("invalid"));
    };

    store(&owner, key, &value, Some(user)).await?;

    Ok(Ok(()))
}

async fn store(owner: &str, key: &str, value: &Value, actor: Option<&User>) -> laravel::Result<()> {
    Setting::update_or_create(
        Setting::key.eq(key) & Setting::owner.eq(owner),
        create!(Setting {
            value: value.clone(),
            updated_by: actor.map(|actor| actor.id),
            ..
        }),
    )
    .await?;
    laravel::resolve::<SettingsCache>().await?.forget(owner);

    Ok(())
}
