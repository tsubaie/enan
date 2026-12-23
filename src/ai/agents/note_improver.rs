use laravel::ai::{self, Agent};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// AI-B05: writing refinement presets available on editable notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NoteImprovePreset {
    Minutes,
    CleanUp,
    Summarize,
    Translate,
}

impl NoteImprovePreset {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Minutes => "minutes",
            Self::CleanUp => "clean_up",
            Self::Summarize => "summarize",
            Self::Translate => "translate",
        }
    }
}

/// AI-B05, AI-B06: streams editable Markdown refinements of a single note without ever fabricating
/// decisions, owners, dates, or figures, and while preserving existing `@Name` mentions verbatim.
pub struct NoteImproverAgent {
    pub preset: NoteImprovePreset,
    pub target_locale: Option<String>,
    pub note_title: String,
    pub note_date: String,
    pub existing_mentions: Vec<String>,
}

#[ai::agent(timeout = 60.seconds())]
impl Agent for NoteImproverAgent {
    fn instructions(&self) -> String {
        let task = match self.preset {
            NoteImprovePreset::Minutes => {
                "Reformat the note into clear, structured Minutes of Meeting in the same language as the source note. \
                 Use Markdown headings for the sections supported by the source (such as Attendees, Discussion, \
                 Proposals, Agreed Decisions, Action Items, and Open Questions). \
                 STRICT ZERO-FABRICATION RULE: Clearly distinguish discussion, tentative proposals, and agreed \
                 decisions. A suggestion or option (e.g., \"we could approve the budget next week\" or \"نقدر نعتمد...\") \
                 must NEVER be rewritten as an agreed decision. Never invent decisions, owners, dates, figures, or \
                 attendees. Put missing owners, unclear dates, or unresolved questions visibly under Open Questions. \
                 Format Action Items as a clean bulleted list or table (not `- [ ]` checkboxes) so promoted linked \
                 tasks remain the single source of completion state."
            }
            NoteImprovePreset::CleanUp => {
                "Clean up the writing for executive clarity, grammar, structure, and flow in the same language as \
                 the source note. Keep every fact, decision, figure, date, and tentative qualifier faithful to the \
                 original without adding or removing substance."
            }
            NoteImprovePreset::Summarize => {
                "Write a concise executive summary of the note in the same language as the source note. Highlight \
                 key points, any explicitly agreed decisions, and next steps without fabricating facts or turning \
                 proposals into decisions."
            }
            NoteImprovePreset::Translate => match self.target_locale.as_deref() {
                Some("ar") => {
                    "Translate the note faithfully into clear, natural Modern Standard Arabic suitable for executive \
                     notes. Preserve Markdown structure, numbers, dates, and exact meaning without adding or omitting facts."
                }
                Some("en") => {
                    "Translate the note faithfully into clear, natural executive English. Preserve Markdown structure, \
                     numbers, dates, and exact meaning without adding or omitting facts."
                }
                _ => {
                    "Translate the note faithfully between Arabic and English (if predominantly Arabic, translate to \
                     English; if predominantly English, translate to Arabic). Preserve Markdown structure, numbers, \
                     dates, and exact meaning without adding or omitting facts."
                }
            },
        };

        let mentions_rule = if self.existing_mentions.is_empty() {
            "Do not invent or add any `@Name` mentions that do not appear in the source note.".to_owned()
        } else {
            let list = self
                .existing_mentions
                .iter()
                .map(|name| format!("@{name}"))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "Existing `@Name` mentions in this note grant workspace access: {list}. \
                 Preserve these exact `@Name` tokens verbatim in their exact original spelling and script — \
                 never translate, rename, add, or drop any `@Name` mention."
            )
        };

        format!(
            "You are an executive note editor for Enan.\n\
             Note title: {}\n\
             Note date: {}\n\n\
             Task: {task}\n\n\
             Mentions rule: {mentions_rule}\n\n\
             Output rules: Return ONLY the improved Markdown note body. Do not wrap the response in outer \
             ```markdown code fences, and do not add preamble or commentary.",
            self.note_title, self.note_date
        )
    }
}
