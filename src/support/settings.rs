use laravel::Enum;
use serde_json::{Value, json};

use crate::config::mcp::Mcp;
use crate::config::workspace::Workspace;
use crate::models::{AiProviderKind, NotificationKind};
use crate::support::tasks::TaskView;

/// Hidden request-context keys carrying workspace settings and member preferences (ADMIN-B07, ADMIN-B42, ACCT-B04).
pub const TIMEZONE: &str = "workspace.timezone";
pub const NAME: &str = "workspace.name";
pub const WALLPAPER: &str = "workspace.wallpaper";
pub const PALETTE: &str = "workspace.palette";
pub const GLOW: &str = "workspace.glow";
pub const ACCENT: &str = "workspace.accent";
pub const TASKS_VIEW: &str = "tasks.default_view";
pub const ARABIC_NUMERALS: &str = "workspace.arabic_numerals";
pub const THEME: &str = "user.theme";
pub const USER_NUMERALS: &str = "user.numerals";
/// ASST-B16: whether the Assistant's floating button is shown to the member.
pub const ASSISTANT_BUTTON: &str = "user.assistant_button";
/// ASST-C03: whether a voice call shows what is said.
pub const ASSISTANT_CAPTIONS: &str = "user.assistant_captions";
/// ASST-B13: what an administrator tells the Assistant about themselves.
pub const ABOUT_ME: &str = "user.about_me";
const MAX_ABOUT_ME: usize = 300;
pub const AI_ENABLED: &str = "ai.enabled";
pub const AI_ACCESS: &str = "ai.access";
pub const AI_ACCESS_MEMBERS: &str = "ai.access_members";
pub const AI_SEMANTIC_SEARCH_ENABLED: &str = "ai.semantic_search_enabled";
pub const AI_ASSISTANT_CHAT_ENABLED: &str = "ai.assistant_chat_enabled";
pub const AI_ASSISTANT_AVATAR: &str = "ai.assistant_avatar";
pub const AI_ASSISTANT_NAME: &str = "ai.assistant_name";
pub const AI_ASSISTANT_PERSONALITY: &str = "ai.assistant_personality";

/// ADMIN-B07: the settings registry. Keys are the contract: each has a default and a rule for what
/// it accepts, and a key that is not here cannot be read or written.
pub const WORKSPACE_KEYS: &[&str] = &[
    "workspace.name",
    "workspace.principal_person_id",
    "workspace.default_locale",
    "workspace.timezone",
    "workspace.arabic_numerals",
    "workspace.wallpaper",
    "workspace.palette",
    "workspace.glow",
    "workspace.accent",
    "retention.trash_days",
    "retention.backup_count",
    "auth.sign_in_methods",
    "notes.types",
    "notes.default_type",
    "notes.templates",
    "kpis.status_thresholds",
    "tasks.default_view",
    "notifications.channels",
    "mcp.enabled",
    "mcp.read_only",
    "ai.enabled",
    "ai.access",
    "ai.access_members",
    "ai.local_only",
    "ai.failover_enabled",
    "ai.monthly_budget_micros",
    "ai.budget_warning_percent",
    "ai.voice_retention_mode",
    "ai.voice_retention_days",
    "ai.transcript_retention_days",
    "ai.semantic_search_enabled",
    "ai.semantic_indexing_paused",
    "ai.semantic_approved_destination",
    "ai.search_text_approval",
    "ai.search_alias_approval",
    "ai.semantic_backfill_budget_micros",
    "ai.assistant_chat_enabled",
    "ai.assistant_chat_monthly_budget_micros",
    "ai.assistant_call_enabled",
    "ai.assistant_call_monthly_budget_micros",
    "ai.assistant_call_model",
    "ai.assistant_call_voice",
    "ai.assistant_avatar",
    "ai.assistant_name",
    "ai.assistant_personality",
];

/// ACCT-B04: a member's own preferences. With no value saved, the workspace's applies (ACCT-I03).
pub const USER_KEYS: &[&str] = &[
    "user.locale",
    "user.theme",
    "user.numerals",
    ASSISTANT_BUTTON,
    ASSISTANT_CAPTIONS,
    ABOUT_ME,
];

pub const WALLPAPERS: &[&str] = &["ribbon", "copper", "jade", "neon", "folds", "stone", "arc", "sky"];
/// ADMIN-B80: the colours of the dark theme.
pub const PALETTES: &[&str] = &["graphite", "classic"];
/// ADMIN-B80: the highlight colours of Modern, as `tokens.css` defines them.
pub const ACCENTS: &[&str] = &["blue", "teal", "green", "gold", "rose", "violet", "silver"];
/// ADMIN-B80: percent of the designed strength; 0 is no glow.
const MAX_GLOW: u64 = 150;
pub const SIGN_IN_METHODS: &[&str] = &["password", "code", "google", "passkey"];
/// ASST-B03: the faces the mobile app has too, by the same names.
pub const ASSISTANT_AVATARS: &[&str] = &["classic", "visor", "arch", "bubble"];
/// ASST-C01: what a call can be held with, and through whom. Each model has its prices in `ai::realtime`.
pub const CALL_MODELS: &[(&str, AiProviderKind)] = &[
    ("gpt-realtime-2.1", AiProviderKind::Openai),
    ("gpt-realtime-2.1-mini", AiProviderKind::Openai),
    ("eleven_realtime_v1_max", AiProviderKind::Elevenlabs),
    ("eleven_realtime_v1_mini", AiProviderKind::Elevenlabs),
    ("gemini-live-1", AiProviderKind::Gemini),
];
/// The first two are the ones OpenAI recommends.
pub const OPENAI_VOICES: &[(&str, &str)] = &[
    ("marin", ""),
    ("cedar", ""),
    ("alloy", ""),
    ("ash", ""),
    ("ballad", ""),
    ("coral", ""),
    ("echo", ""),
    ("sage", ""),
    ("shimmer", ""),
    ("verse", ""),
];
/// With Google's own word for each.
pub const GEMINI_VOICES: &[(&str, &str)] = &[
    ("Kore", "Firm"),
    ("Charon", "Informative"),
    ("Zephyr", "Bright"),
    ("Puck", "Upbeat"),
    ("Fenrir", "Excitable"),
    ("Leda", "Youthful"),
    ("Orus", "Firm"),
    ("Aoede", "Breezy"),
    ("Callirrhoe", "Easy-going"),
    ("Autonoe", "Bright"),
    ("Enceladus", "Breathy"),
    ("Iapetus", "Clear"),
    ("Umbriel", "Easy-going"),
    ("Algieba", "Smooth"),
    ("Despina", "Smooth"),
    ("Erinome", "Clear"),
    ("Algenib", "Gravelly"),
    ("Rasalgethi", "Informative"),
    ("Laomedeia", "Upbeat"),
    ("Achernar", "Soft"),
    ("Alnilam", "Firm"),
    ("Schedar", "Even"),
    ("Gacrux", "Mature"),
    ("Pulcherrima", "Forward"),
    ("Achird", "Friendly"),
    ("Zubenelgenubi", "Casual"),
    ("Vindemiatrix", "Gentle"),
    ("Sadachbia", "Lively"),
    ("Sadaltager", "Knowledgeable"),
    ("Sulafat", "Warm"),
];
/// NOTIF-B30: with nothing saved, these kinds are also emailed; every kind shows in the app.
const EMAILED_BY_DEFAULT: [NotificationKind; 3] = [
    NotificationKind::TaskAssigned,
    NotificationKind::NoteMentioned,
    NotificationKind::CommentMentioned,
];

pub fn default_of(key: &str) -> Option<Value> {
    Some(match key {
        // Until an administrator saves one, the name and the time zone are the server's own.
        "workspace.name" => json!(laravel::config().app.name),
        "workspace.timezone" => json!(laravel::config().section::<Workspace>().timezone),
        // `tasks.default_view`: none chosen means the view is worked out from what is due.
        "workspace.principal_person_id" | "notes.default_type" | "tasks.default_view" => Value::Null,
        "workspace.default_locale" | "user.locale" => json!("en"),
        "workspace.arabic_numerals" => json!(false),
        "workspace.wallpaper" => json!("jade"),
        "workspace.palette" => json!("graphite"),
        "workspace.glow" => json!(100_u64),
        "workspace.accent" => json!("blue"),
        "ai.assistant_avatar" => json!("classic"),
        "retention.trash_days" => json!(30),
        "retention.backup_count" => json!(14),
        // MCP-B22: until an administrator saves one, the server's own variables say.
        "mcp.enabled" => json!(laravel::config().section::<Mcp>().enabled),
        "mcp.read_only" => json!(laravel::config().section::<Mcp>().read_only),
        // AI-B01, AI-B03, AI-B04, AI-B15, VOICE-B05..B06: AI and semantic search start off; local-only
        // and failover are off; monthly budget defaults to $50.00 (50,000,000 micro-dollars) with an 80%
        // warning threshold, and initial semantic backfill defaults to a $5.00 cap.
        "ai.enabled"
        | "ai.local_only"
        | "ai.failover_enabled"
        | "ai.semantic_search_enabled"
        | "ai.semantic_indexing_paused"
        | "ai.assistant_chat_enabled"
        | "ai.assistant_call_enabled" => json!(false),
        "ai.search_alias_approval"
        | "ai.search_text_approval"
        | "ai.semantic_approved_destination"
        | "ai.assistant_chat_monthly_budget_micros"
        | "ai.assistant_call_monthly_budget_micros"
        | "ai.assistant_name"
        | "ai.assistant_personality" => Value::Null,
        "ai.assistant_call_model" => json!(CALL_MODELS[0].0),
        "ai.assistant_call_voice" => json!(OPENAI_VOICES[0].0),
        "ai.semantic_backfill_budget_micros" => json!(5_000_000_u64),
        // AI-B14: who may use AI while it is on; the list counts only when it is `selected`.
        "ai.access" => json!("everyone"),
        "ai.access_members" => json!([]),
        "ai.monthly_budget_micros" => json!(50_000_000_u64),
        "ai.budget_warning_percent" => json!(80_u64),
        "ai.voice_retention_mode" => json!("review_or_days"),
        "ai.voice_retention_days" | "ai.transcript_retention_days" => json!(7_u64),
        "auth.sign_in_methods" => json!(["password", "code", "google"]),
        "notes.types" | "notes.templates" => json!([]),
        "kpis.status_thresholds" => json!({
            "higher": { "on": 0.99, "near": 0.85 },
            "lower": { "on": 1.01, "near": 1.18 },
        }),
        "notifications.channels" => Value::Object(
            NotificationKind::VARIANTS
                .iter()
                .copied()
                .map(|kind| {
                    let email = EMAILED_BY_DEFAULT.contains(&kind);

                    (kind_name(kind), json!({ "in_app": true, "email": email }))
                })
                .collect(),
        ),
        "user.theme" => json!("dark"),
        "user.numerals" => json!("western"),
        ASSISTANT_BUTTON | ASSISTANT_CAPTIONS => json!("shown"),
        ABOUT_ME => Value::Null,
        _ => return None,
    })
}

/// ASST-C11: a name or an id, as the voice services write them.
pub fn is_voice(text: &str) -> bool {
    (1..=64).contains(&text.len()) && text.chars().all(|letter| letter.is_ascii_alphanumeric())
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
        "workspace.timezone" => value.as_str().is_some_and(is_timezone),
        "workspace.arabic_numerals"
        | "mcp.enabled"
        | "mcp.read_only"
        | "ai.enabled"
        | "ai.local_only"
        | "ai.failover_enabled"
        | "ai.semantic_search_enabled"
        | "ai.semantic_indexing_paused"
        | "ai.assistant_chat_enabled"
        | "ai.assistant_call_enabled" => value.is_boolean(),
        "ai.search_alias_approval" | "ai.search_text_approval" | "ai.semantic_approved_destination" => {
            value.is_null()
                || value
                    .as_str()
                    .is_some_and(|target| !target.is_empty() && target.len() <= 512)
        }
        "ai.semantic_backfill_budget_micros"
        | "ai.assistant_chat_monthly_budget_micros"
        | "ai.assistant_call_monthly_budget_micros" => value.is_null() || whole_within(value, 10_000_000_000),
        "ai.assistant_avatar" => one_of(value, ASSISTANT_AVATARS),
        "ai.assistant_call_model" => value
            .as_str()
            .is_some_and(|model| CALL_MODELS.iter().any(|(id, _)| *id == model)),
        // ElevenLabs has a list for each account, so only the shape of a voice is known here.
        "ai.assistant_call_voice" => value.as_str().is_some_and(is_voice),
        "ai.assistant_name" => value.is_null() || value.as_str().is_some_and(|text| text.trim().chars().count() <= 80),
        "ai.assistant_personality" => {
            value.is_null() || value.as_str().is_some_and(|text| text.trim().chars().count() <= 2_000)
        }
        "ai.access" => one_of(value, &["everyone", "admins", "selected"]),
        "ai.access_members" => list(value)?.iter().all(|id| id.as_str().is_some_and(is_uuid)),
        "ai.monthly_budget_micros" => value.is_null() || whole_within(value, 10_000_000_000),
        "ai.budget_warning_percent" => value.as_u64().is_some_and(|percent| (1..=99).contains(&percent)),
        "ai.voice_retention_mode" => one_of(value, &["review_or_days", "after_transcription", "days", "indefinite"]),
        "ai.voice_retention_days" | "ai.transcript_retention_days" => {
            value.as_u64().is_some_and(|days| (1..=3650).contains(&days))
        }
        "workspace.wallpaper" => one_of(value, WALLPAPERS),
        "workspace.palette" => one_of(value, PALETTES),
        "workspace.glow" => whole_within(value, MAX_GLOW),
        "workspace.accent" => one_of(value, ACCENTS),
        // ADMIN-B48: 0 means never.
        "retention.trash_days" => whole_within(value, 3650),
        "retention.backup_count" => whole_within(value, 100),
        "auth.sign_in_methods" => !list(value)?.is_empty() && each_one_of(value, SIGN_IN_METHODS),
        "notes.types" => is_vocabularies(value, false),
        "notes.templates" => is_vocabularies(value, true),
        "notes.default_type" => value.is_null() || value.as_str().is_some_and(|id| id.len() <= MAX_ID),
        "kpis.status_thresholds" => is_thresholds(value),
        "tasks.default_view" => {
            value.is_null() || serde_json::from_value::<TaskView>(value.clone()).ok()? != TaskView::Trash
        }
        "notifications.channels" => is_channels(value),
        "user.theme" => one_of(value, &["dark", "light"]),
        "user.numerals" => one_of(value, &["western", "arabic"]),
        ASSISTANT_BUTTON | ASSISTANT_CAPTIONS => one_of(value, &["shown", "hidden"]),
        ABOUT_ME => value
            .as_str()
            .is_some_and(|text| !text.trim().is_empty() && text.chars().count() <= MAX_ABOUT_ME),
        _ => false,
    };

    valid.then(|| value.clone())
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

/// NOTIF-B30: every kind is named once, with a yes or no for the app and for email.
fn is_channels(value: &Value) -> bool {
    value.as_object().is_some_and(|kinds| {
        kinds.len() == NotificationKind::VARIANTS.len()
            && kinds.iter().all(|(kind, channels)| {
                serde_json::from_value::<NotificationKind>(json!(kind)).is_ok()
                    && channels.as_object().is_some_and(|channels| {
                        channels.len() == 2
                            && channels.get("in_app").is_some_and(Value::is_boolean)
                            && channels.get("email").is_some_and(Value::is_boolean)
                    })
            })
    })
}

/// A kind as it is stored: `task.assigned`.
fn kind_name(kind: NotificationKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|name| name.as_str().map(str::to_owned))
        .unwrap_or_default()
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
