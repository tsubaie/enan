use laravel::ai::{self, Agent, Schema, Tools};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::ToSpan;
use laravel::time::civil::{Date, Weekday};
use serde::{Deserialize, Serialize};

use crate::ai::tools::workspace::{
    find_related_decisions, find_related_notes, find_related_tasks, lookup_committee_decisions,
    lookup_existing_note_tasks, lookup_people, lookup_workspace_tags,
};
use crate::models::{TaskPriority, ViewerScope};

/// Which structured suggestion set to generate for an editable note (`AI-B07`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NotePlanMode {
    ExtractTasksAndDecisions,
    SuggestTags,
    MinutesFollowUps,
}

impl NotePlanMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ExtractTasksAndDecisions => "extract_tasks_and_decisions",
            Self::SuggestTags => "suggest_tags",
            Self::MinutesFollowUps => "minutes_follow_ups",
        }
    }
}

/// Externally-tagged priority enum compatible with strict provider JSON Schema rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Schema)]
#[serde(rename_all = "snake_case")]
pub enum PlannedPriority {
    Low,
    Medium,
    High,
    Urgent,
}

impl From<PlannedPriority> for TaskPriority {
    fn from(value: PlannedPriority) -> Self {
        match value {
            PlannedPriority::Low => Self::Low,
            PlannedPriority::Medium => Self::Medium,
            PlannedPriority::High => Self::High,
            PlannedPriority::Urgent => Self::Urgent,
        }
    }
}

/// One suggested follow-up task grounded in a source passage (`AI-B07`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, Schema)]
pub struct PlannedTask {
    /// Concise, actionable task title in the note's language (max 500 chars).
    pub title: String,
    /// Optional short context from the note (never fabricated).
    pub description: Option<String>,
    /// Person name explicitly named as owner in the source passage, if any.
    pub owner_name: Option<String>,
    /// Matching workspace person UUID string if uniquely identified, otherwise null.
    pub owner_id: Option<String>,
    /// Explicit due date as YYYY-MM-DD when unambiguous, otherwise null.
    pub due_date: Option<String>,
    /// Priority only when explicitly signaled in the note, otherwise null.
    pub priority: Option<PlannedPriority>,
    /// Verbatim quote from the source note supporting this task.
    pub source_quote: String,
    /// True when the date was vague (e.g. "soon", "before Wednesday") rather than a fixed date.
    #[serde(default)]
    pub date_unclear: bool,
}

/// One suggested formal committee decision grounded in a source passage (`AI-B07`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, Schema)]
pub struct PlannedDecision {
    /// Clear statement of the agreed decision in the note's language.
    pub title: String,
    /// Optional rationale or conditions explicitly stated in the note.
    pub rationale: Option<String>,
    /// Decision date as YYYY-MM-DD (defaults to note date when omitted).
    pub decision_date: Option<String>,
    /// Verbatim quote from the source note proving this decision was agreed.
    pub source_quote: String,
    /// True if wording was tentative/proposed rather than explicitly agreed.
    #[serde(default)]
    pub tentative: bool,
}

/// One suggested tag grounded in the note (`AI-B07`, `NOTES-I03`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, Schema)]
pub struct PlannedTag {
    /// Concise tag label (max 50 chars), reusing existing workspace tag wording when applicable.
    pub name: String,
    /// Verbatim quote or phrase from the source note supporting this tag.
    pub source_quote: String,
}

/// Structured output returned by [`NotePlannerAgent`] (`AI-B07`).
#[derive(Clone, Debug, Default, Serialize, Deserialize, Schema)]
pub struct NotePlanOutput {
    #[serde(default)]
    pub tasks: Vec<PlannedTask>,
    #[serde(default)]
    pub decisions: Vec<PlannedDecision>,
    #[serde(default)]
    pub tags: Vec<PlannedTag>,
}

/// AI-B07: Read-only grounded planner extracting editable task, decision, and tag proposals from a note.
pub struct NotePlannerAgent {
    pub user_id: Uuid,
    pub semantic_search_enabled: bool,
    /// Set only when this attempt's model may receive passages from other notes (AI-B16).
    pub note_search_approval: Option<String>,
    pub mode: NotePlanMode,
    pub note_id: Uuid,
    pub viewer: Option<ViewerScope>,
    pub committee_id: Option<Uuid>,
    pub committee_name: Option<String>,
    pub allow_decisions: bool,
    pub note_title: String,
    pub note_date: Date,
    pub today: Date,
    pub existing_tags: Vec<String>,
    pub workspace_tags: Vec<String>,
    pub existing_task_titles: Vec<String>,
    pub assignable_people: Vec<(Uuid, String)>,
}

#[ai::agent(output = NotePlanOutput, max_steps = 4, timeout = 90.seconds())]
impl Agent for NotePlannerAgent {
    fn instructions(&self) -> String {
        let mode_goal = match self.mode {
            NotePlanMode::ExtractTasksAndDecisions => {
                "Extract concrete follow-up tasks and (only if a committee is attached and allowed) explicitly agreed \
                 formal committee decisions from the note. Return an empty `tags` array."
            }
            NotePlanMode::SuggestTags => {
                "Suggest up to 5 concise, high-signal tags for this note. Prefer reusing existing workspace tags \
                 when they fit, and do not repeat tags already on the note. Return empty `tasks` and `decisions` arrays."
            }
            NotePlanMode::MinutesFollowUps => {
                "Extract concrete follow-up tasks, explicitly agreed formal committee decisions (only when allowed), \
                 and up to 5 concise tags for this meeting note."
            }
        };

        let decisions_rule = if self.allow_decisions {
            format!(
                "Committee attached: {}. Only emit a `decisions` item when the note explicitly states an agreed \
                 decision or resolution. NEVER turn a discussion topic, option, or tentative proposal (e.g. \"we could \
                 approve...\" / \"نقدر نعتمد...\") into a final decision — if a proposal is ambiguous, either omit it \
                 or mark `tentative: true`.",
                self.committee_name.as_deref().unwrap_or("Committee"),
            )
        } else {
            "No editable committee is attached to this note: ALWAYS return an empty `decisions` array.".to_owned()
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

        let existing_tasks_hint = if self.existing_task_titles.is_empty() {
            "None.".to_owned()
        } else {
            self.existing_task_titles.join(" | ")
        };

        let current_tags_hint = if self.existing_tags.is_empty() {
            "None.".to_owned()
        } else {
            self.existing_tags.join(", ")
        };

        let workspace_tags_hint = if self.workspace_tags.is_empty() {
            "None yet.".to_owned()
        } else {
            self.workspace_tags
                .iter()
                .take(60)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        };

        let semantic_hint = if self.semantic_search_enabled {
            "\n- Semantic workspace lookup tools (`find_related_tasks`, `find_related_decisions`) \
             are available: when proposing a task or formal decision, you may check related existing workspace items \
             to stay consistent and avoid duplicates."
        } else {
            ""
        };

        format!(
            "You are an executive assistant planning reviewable suggestions for Enan.\n\
             Note title: {}\n\
             Note date: {}\n\
             Workspace today: {}\n\n\
             14-day bilingual calendar (for resolving relative dates):\n{}\n\n\
             Task: {mode_goal}\n\n\
             Grounding & zero-fabrication rules:\n\
             - Every task, decision, and tag MUST include a verbatim `source_quote` copied from the note.\n\
             - Never invent owners, deadlines, numbers, or decisions that do not appear in the note.\n\
             - If a deadline is vague or constrained (e.g. \"before Wednesday\" / \"قبل الأربعاء\" or \"next month\"), \
               set `due_date: null` and `date_unclear: true` rather than guessing.\n\
             - Set `owner_id` ONLY when a single person from the directory uniquely matches the named owner; \
               otherwise leave `owner_id: null` and keep `owner_name` verbatim.\n\
             - Do not duplicate existing linked tasks unless the note clearly describes a separate action.{semantic_hint}\n\
             - {decisions_rule}\n\n\
             Workspace context (scoped to caller):\n\
             - Assignable people: {people_hint}\n\
             - Already linked tasks on this note: {existing_tasks_hint}\n\
             - Tags already on this note: {current_tags_hint}\n\
             - Existing workspace tags (prefer exact spelling): {workspace_tags_hint}",
            self.note_title,
            self.note_date,
            self.today,
            calendar_window(self.today),
        )
    }

    fn tools(&self) -> Tools<Self> {
        let mut tools = ai::tools![
            lookup_people,
            lookup_existing_note_tasks,
            lookup_workspace_tags,
            lookup_committee_decisions,
        ];
        if self.semantic_search_enabled {
            tools = tools
                .with(find_related_tasks(self.user_id))
                .with(find_related_decisions(self.user_id, self.committee_id));
        }
        if self.semantic_search_enabled
            && let Some(approval) = &self.note_search_approval
        {
            tools = tools.with(find_related_notes(self.user_id, Some(self.note_id), approval.clone()));
        }
        tools
    }
}

/// 14-day bilingual EN/AR calendar window anchored on workspace `today` (`AI-B07`).
pub fn calendar_window(today: Date) -> String {
    (0..14_i64)
        .map(|offset| {
            let date = today.saturating_add(offset.days());
            let (en, ar) = weekday_names(date.weekday());
            format!("- {date} ({en} / {ar})")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const fn weekday_names(day: Weekday) -> (&'static str, &'static str) {
    match day {
        Weekday::Monday => ("Monday", "الإثنين"),
        Weekday::Tuesday => ("Tuesday", "الثلاثاء"),
        Weekday::Wednesday => ("Wednesday", "الأربعاء"),
        Weekday::Thursday => ("Thursday", "الخميس"),
        Weekday::Friday => ("Friday", "الجمعة"),
        Weekday::Saturday => ("Saturday", "السبت"),
        Weekday::Sunday => ("Sunday", "الأحد"),
    }
}
