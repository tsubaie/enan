use laravel::ai::{self, Agent, Schema, Tools};
use laravel::str::Uuid;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::ai::agents::note_planner::{PlannedPriority, calendar_window};
use crate::ai::tools::workspace::{lookup_voice_people, lookup_voice_workspace_tags};
use crate::models::{ViewerScope, VoiceCaptureMode};

/// Structured note draft extracted from a private voice capture (`VOICE-B08`, `VOICE-B09`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, Schema)]
pub struct PlannedVoiceNote {
    /// Clear, concise note title in the speaker's language (max 500 chars).
    pub title: String,
    /// Structured Markdown body faithfully capturing the speaker's points (never fabricated).
    pub content: String,
    /// Note date as YYYY-MM-DD anchored to the recording date in workspace timezone.
    pub note_date: Option<String>,
    /// Existing active committee name explicitly referenced in the recording, if any.
    #[serde(default)]
    pub committee_name: Option<String>,
    /// Matching workspace committee UUID string if uniquely identified, otherwise null.
    #[serde(default)]
    pub committee_id: Option<String>,
    /// Up to 5 concise tags (preferring existing workspace tags).
    #[serde(default)]
    pub tags: Vec<String>,
    /// Verbatim excerpt from the transcript supporting this note.
    pub source_quote: String,
    /// Approximate start timestamp in seconds from the transcript segments, if known.
    pub evidence_timestamp_seconds: Option<f64>,
}

/// Structured task draft extracted from a private voice capture (`VOICE-B08`, `VOICE-B09`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, Schema)]
pub struct PlannedVoiceTask {
    /// Concise, actionable task title in the speaker's language (max 500 chars).
    pub title: String,
    /// Optional context or relative-date constraint (e.g. "before Wednesday" / "قبل الأربعاء").
    pub description: Option<String>,
    /// Person name explicitly named as owner in the recording, if any.
    pub owner_name: Option<String>,
    /// Matching workspace person UUID string if uniquely identified, otherwise null.
    pub owner_id: Option<String>,
    /// Existing active committee name explicitly referenced for this task, if any.
    #[serde(default)]
    pub committee_name: Option<String>,
    /// Matching workspace committee UUID string if uniquely identified, otherwise null.
    #[serde(default)]
    pub committee_id: Option<String>,
    /// Explicit due date as YYYY-MM-DD when unambiguous, otherwise null.
    pub due_date: Option<String>,
    /// Priority only when explicitly signaled in speech, otherwise null.
    pub priority: Option<PlannedPriority>,
    /// True when this task belongs under the drafted note from the same capture.
    #[serde(default)]
    pub link_to_note: bool,
    /// Verbatim excerpt from the transcript supporting this task.
    pub source_quote: String,
    /// True when the date was vague (e.g. "soon", "before Wednesday") or the recording date was uncertain.
    #[serde(default)]
    pub date_unclear: bool,
    /// Approximate start timestamp in seconds from the transcript segments, if known.
    pub evidence_timestamp_seconds: Option<f64>,
}

/// Structured output returned by [`VoicePlannerAgent`] (`VOICE-B08`, `VOICE-B09`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, Schema)]
pub struct VoicePlanOutput {
    pub note: Option<PlannedVoiceNote>,
    #[serde(default)]
    pub tasks: Vec<PlannedVoiceTask>,
}

/// VOICE-B08: Grounded bilingual executive voice planner drafting reviewable Note and Task proposals
/// anchored to capture time and workspace timezone.
pub struct VoicePlannerAgent {
    pub mode: VoiceCaptureMode,
    pub viewer: Option<ViewerScope>,
    pub speaker: Option<(Option<Uuid>, String)>,
    pub capture_local_date: Date,
    pub capture_local_time: String,
    pub workspace_timezone: String,
    pub captured_at_uncertain: bool,
    pub workspace_tags: Vec<String>,
    pub assignable_people: Vec<(Uuid, String)>,
    pub active_committees: Vec<(Uuid, String)>,
}

#[ai::agent(output = VoicePlanOutput, max_steps = 4, timeout = 90.seconds())]
impl Agent for VoicePlannerAgent {
    fn instructions(&self) -> String {
        let mode_rule = match self.mode {
            VoiceCaptureMode::Auto => {
                "Inspect the transcript and decide cleanly: if the speaker is dictating action item(s) only, set \
                 `note: null` and return `tasks`; if the speaker is summarizing thoughts or a meeting, draft a \
                 structured `note` plus any follow-up `tasks` with `link_to_note: true`."
            }
            VoiceCaptureMode::Task => {
                "Task mode: ALWAYS set `note: null` and extract concrete actionable `tasks` only."
            }
            VoiceCaptureMode::Note => {
                "Note mode: ALWAYS draft one structured `note` and return an empty `tasks` array."
            }
            VoiceCaptureMode::Meeting => {
                "Meeting mode: Draft structured Meeting Minutes in `note` (concise sections: Summary, Discussion, \
                 Next Steps — never fabricate decisions) and extract concrete follow-up `tasks` with `link_to_note: true`."
            }
            VoiceCaptureMode::Transcript => "Transcript-only mode: return `note: null` and an empty `tasks` array.",
        };

        let date_certainty_rule = if self.captured_at_uncertain {
            "IMPORTANT: This audio was imported and its recording date was NOT confirmed. Do NOT convert relative \
             phrases like \"tomorrow\" or \"next week\" into fixed `due_date` values — leave `due_date: null`, \
             preserve the original wording in `description`, and set `date_unclear: true`."
        } else {
            "Resolve relative dates (\"tomorrow\" / \"بكرة\", \"next Sunday\" / \"الأحد الجاي\") strictly against \
             the Recording Date below (NOT today). For constraints like \"before Wednesday\" / \"قبل الأربعاء\" \
             or \"by end of week\", preserve the exact constraint phrase in `description` and set `date_unclear: true` \
             unless a single exact date was stated."
        };

        let speaker_hint = match &self.speaker {
            Some((Some(person_id), name)) => format!("{name} ({person_id})"),
            Some((None, name)) => name.clone(),
            None => "Unknown".to_owned(),
        };

        let people_hint = if self.assignable_people.is_empty() {
            "None listed.".to_owned()
        } else {
            self.assignable_people
                .iter()
                .take(40)
                .map(|(id, name)| format!("{name} ({id})"))
                .collect::<Vec<_>>()
                .join(", ")
        };

        let tags_hint = if self.workspace_tags.is_empty() {
            "None yet.".to_owned()
        } else {
            self.workspace_tags
                .iter()
                .take(60)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };

        let committees_hint = if self.active_committees.is_empty() {
            "None listed.".to_owned()
        } else {
            self.active_committees
                .iter()
                .take(40)
                .map(|(id, name)| format!("{name} ({id})"))
                .collect::<Vec<_>>()
                .join(", ")
        };

        format!(
            "You are an executive assistant planning reviewable Notes and Tasks from a private voice transcript for Enan.\n\
             Speaker (recorder): {speaker_hint}\n\
             Recording date (workspace timezone {}): {} at {}\n\n\
             14-day bilingual calendar anchored to Recording Date:\n{}\n\n\
             Mode rule: {mode_rule}\n\n\
             Date & constraint rules:\n\
             - {date_certainty_rule}\n\n\
             Grounding, bilingual & zero-fabrication rules:\n\
             - Preserve the speaker's language (Saudi Arabic, Modern Standard Arabic, English, or mixed AR+EN). \
               Keep proper nouns, English acronyms, exact numbers, percentages, and currency amounts verbatim.\n\
             - Every note and task MUST include a verbatim `source_quote` copied from the transcript.\n\
             - When speaker timestamps (e.g. [00:12]) appear in the transcript, set `evidence_timestamp_seconds` \
               to the matching second offset (e.g. 12.0).\n\
             - For task owners: check the Assignable people list below. If the speaker assigns a task to themselves \
               (\"me\" / \"لي\" / \"مسندة لي\"), use the Speaker's UUID if they are in the assignable list. \
               Speech-to-text often makes 1-2 letter phonetic errors on Arabic/English family names (e.g. السباعي vs السبيعي): \
               when a spoken name clearly and uniquely matches one assignable person despite a minor phonetic misspelling, \
               set `owner_id` to their UUID and `owner_name` to their exact directory name. \
               If two or more people could match or no close match exists, leave `owner_id: null` and keep the spoken name \
               in `owner_name`.\n\
             - For committees: check the Active committees list below. Only set `committee_id` / `committee_name` when \
               the speaker explicitly references a committee or council. Tolerate minor 1-2 letter STT phonetic slips \
               when uniquely matching one active committee, and set `committee_id` to its UUID and `committee_name` to \
               its exact directory name. If ambiguous or not listed, leave `committee_id: null` and keep the spoken \
               name in `committee_name`. Never invent a committee.\n\
             - For note `tags`: prefer reusing exact existing workspace tags when relevant; only invent concise new \
               tags when clearly warranted.\n\
             - Never invent tasks, owners, dates, priorities, or formal decisions not explicitly spoken.\n\n\
             Assignable people in caller's workspace: {people_hint}\n\
             Active committees in caller's workspace: {committees_hint}\n\
             Existing workspace tags (prefer reusing exact wording): {tags_hint}",
            self.workspace_timezone,
            self.capture_local_date,
            self.capture_local_time,
            calendar_window(self.capture_local_date),
        )
    }

    fn tools(&self) -> Tools<Self> {
        ai::tools![lookup_voice_people, lookup_voice_workspace_tags]
    }
}
