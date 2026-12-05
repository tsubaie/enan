use serde_json::{Value, json};

use crate::config::workspace::Workspace;
use crate::support::tasks::TaskView;

/// ADMIN-B07: the settings registry. Keys are the contract: each has a default and a rule for what
/// it accepts, and a key that is not here cannot be read or written.
pub const WORKSPACE_KEYS: &[&str] = &[
    "workspace.name",
    "workspace.principal_person_id",
    "workspace.default_locale",
    "workspace.timezone",
    "workspace.arabic_numerals",
    "workspace.wallpaper",
    "retention.trash_days",
    "retention.backup_count",
    "auth.sign_in_methods",
    "ai.model.default",
    "ai.model.fast",
    "ai.model.transcription",
    "ai.enabled_capabilities",
    "ai.monthly_budget_micros",
    "ai.fallbacks",
    "notes.types",
    "notes.default_type",
    "notes.templates",
    "kpis.status_thresholds",
    "tasks.default_view",
];

/// ACCT-B04: a member's own preferences. With no value saved, the workspace's applies (ACCT-I03).
pub const USER_KEYS: &[&str] = &["user.locale", "user.timezone", "user.theme", "user.numerals"];

pub const WALLPAPERS: &[&str] = &["ribbon", "copper", "jade", "neon", "folds", "stone", "arc", "sky"];
pub const SIGN_IN_METHODS: &[&str] = &["password", "code", "google", "passkey"];
pub const AI_CAPABILITIES: &[&str] = &[
    "tasks.breakdown",
    "notes.refine",
    "notes.suggest_tags",
    "notes.transcribe",
    "kpis.narrative",
];

pub fn default_of(key: &str) -> Option<Value> {
    Some(match key {
        // Until an administrator saves one, the name and the time zone are the server's own.
        "workspace.name" => json!(laravel::config().app.name),
        "workspace.timezone" => json!(laravel::config().section::<Workspace>().timezone),
        // `tasks.default_view`: none chosen means the view is worked out from what is due.
        "workspace.principal_person_id" | "ai.monthly_budget_micros" | "notes.default_type" | "tasks.default_view" => {
            Value::Null
        }
        "workspace.default_locale" | "user.locale" => json!("en"),
        "user.timezone" => json!("UTC"),
        "workspace.arabic_numerals" => json!(false),
        "workspace.wallpaper" => json!("jade"),
        "retention.trash_days" => json!(30),
        "retention.backup_count" => json!(14),
        "auth.sign_in_methods" => json!(["password", "code", "google"]),
        "ai.model.default" => json!("anthropic/claude-opus-5"),
        "ai.model.fast" => json!("anthropic/claude-sonnet-5"),
        "ai.model.transcription" => json!("openai/whisper-large-v3"),
        "ai.enabled_capabilities" => json!(AI_CAPABILITIES),
        "ai.fallbacks" => json!(true),
        "notes.types" | "notes.templates" => json!([]),
        "kpis.status_thresholds" => json!({
            "higher": { "on": 0.99, "near": 0.85 },
            "lower": { "on": 1.01, "near": 1.18 },
        }),
        "user.theme" => json!("dark"),
        "user.numerals" => json!("western"),
        _ => return None,
    })
}

/// The value as it is stored, or `None` when the key does not accept it.
pub fn accept(key: &str, value: &Value) -> Option<Value> {
    let valid = match key {
        "workspace.name" => {
            let name = value.as_str()?.trim();

            return (!name.is_empty() && name.chars().count() <= 200).then(|| json!(name));
        }
        "workspace.principal_person_id" => value.is_null() || value.as_str().is_some_and(is_uuid),
        "workspace.default_locale" | "user.locale" => one_of(value, &["en", "ar"]),
        "workspace.timezone" | "user.timezone" => value.as_str().is_some_and(is_timezone),
        "workspace.arabic_numerals" | "ai.fallbacks" => value.is_boolean(),
        "workspace.wallpaper" => one_of(value, WALLPAPERS),
        // ADMIN-B48: 0 means never.
        "retention.trash_days" => whole_within(value, 3650),
        "retention.backup_count" => whole_within(value, 100),
        "auth.sign_in_methods" => !list(value)?.is_empty() && each_one_of(value, SIGN_IN_METHODS),
        "ai.model.default" | "ai.model.fast" | "ai.model.transcription" => value.as_str().is_some_and(is_model_id),
        "ai.enabled_capabilities" => each_one_of(value, AI_CAPABILITIES),
        "ai.monthly_budget_micros" => {
            value.is_null()
                || value
                    .as_u64()
                    .is_some_and(|micros| (1..=1_000_000_000_000_000).contains(&micros))
        }
        "notes.types" => is_vocabularies(value, false),
        "notes.templates" => is_vocabularies(value, true),
        "notes.default_type" => value.is_null() || value.as_str().is_some_and(|id| id.len() <= MAX_ID),
        "kpis.status_thresholds" => is_thresholds(value),
        "tasks.default_view" => {
            value.is_null() || serde_json::from_value::<TaskView>(value.clone()).ok()? != TaskView::Trash
        }
        "user.theme" => one_of(value, &["dark", "light"]),
        "user.numerals" => one_of(value, &["western", "arabic"]),
        _ => false,
    };

    valid.then(|| value.clone())
}

/// ADMIN-B23: a namespaced OpenRouter model id, such as `anthropic/claude-opus-5` or `~openai/gpt:free`.
pub fn is_model_id(id: &str) -> bool {
    let id = id.strip_prefix('~').unwrap_or(id);
    let Some((provider, model)) = id.split_once('/') else {
        return false;
    };
    let provider_ok = !provider.is_empty()
        && provider
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    let model_ok = model.starts_with(|c: char| c.is_ascii_alphanumeric())
        && model.chars().all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c));

    id.len() <= 200 && provider_ok && model_ok
}

pub fn is_timezone(zone: &str) -> bool {
    laravel::now().in_tz(zone).is_ok()
}

fn is_uuid(text: &str) -> bool {
    text.parse::<laravel::str::Uuid>().is_ok()
}

fn list(value: &Value) -> Option<&Vec<Value>> {
    value.as_array()
}

fn one_of(value: &Value, allowed: &[&str]) -> bool {
    value.as_str().is_some_and(|text| allowed.contains(&text))
}

fn each_one_of(value: &Value, allowed: &[&str]) -> bool {
    list(value).is_some_and(|items| items.iter().all(|item| one_of(item, allowed)))
}

fn whole_within(value: &Value, max: u64) -> bool {
    value.as_u64().is_some_and(|number| number <= max)
}

const MAX_ID: usize = 64;
const MAX_ENTRIES: usize = 50;
const MAX_TEXT: usize = 20_000;

fn is_vocabularies(value: &Value, with_body: bool) -> bool {
    list(value).is_some_and(|entries| {
        entries.len() <= MAX_ENTRIES && entries.iter().all(|entry| is_vocabulary(entry, with_body))
    })
}

/// A note type or template: an identifier, a label in each language, whether it is offered, and for a template its body.
fn is_vocabulary(entry: &Value, with_body: bool) -> bool {
    // A text left empty arrives as null: the framework turns empty input into null, nested input too.
    let text_ok = |text: &Value| text.is_null() || text.as_str().is_some_and(|text| text.chars().count() <= MAX_TEXT);
    let texts = |field: &str| {
        entry.get(field).and_then(Value::as_object).is_some_and(|by_locale| {
            by_locale
                .iter()
                .all(|(locale, text)| ["en", "ar"].contains(&locale.as_str()) && text_ok(text))
        })
    };
    let id_ok = entry
        .get("id")
        .and_then(Value::as_str)
        .is_some_and(|id| !id.is_empty() && id.len() <= MAX_ID);

    id_ok && texts("labels") && entry.get("enabled").is_some_and(Value::is_boolean) && (!with_body || texts("body"))
}

/// KPIS-I04: `on` and `near` are ratios of reading to target. Where higher is better `on` may not
/// sit below `near`; where lower is better the order flips.
fn is_thresholds(value: &Value) -> bool {
    let ratio = |direction: &str, band: &str| {
        value
            .get(direction)?
            .get(band)?
            .as_f64()
            .filter(|ratio| *ratio > 0.0 && *ratio <= 100.0)
    };
    let (Some(higher_on), Some(higher_near), Some(lower_on), Some(lower_near)) = (
        ratio("higher", "on"),
        ratio("higher", "near"),
        ratio("lower", "on"),
        ratio("lower", "near"),
    ) else {
        return false;
    };

    higher_on >= higher_near && lower_on <= lower_near
}
