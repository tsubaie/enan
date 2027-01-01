use laravel::prelude::Enum;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use laravel::str::Uuid;

use crate::models::NoteType;
use crate::support::markdown::{self, plain_text, prose};
use crate::support::search::normalize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoteView {
    #[default]
    All,
    ThisWeek,
    BoardMeeting,
    ExecutiveMeeting,
    SectorMeeting,
    OneOnOne,
    Personal,
    Other,
    Archived,
    Trash,
}

impl NoteView {
    pub fn note_type(self) -> Option<NoteType> {
        Some(match self {
            Self::BoardMeeting => NoteType::BoardMeeting,
            Self::ExecutiveMeeting => NoteType::ExecutiveMeeting,
            Self::SectorMeeting => NoteType::SectorMeeting,
            Self::OneOnOne => NoteType::OneOnOne,
            Self::Personal => NoteType::Personal,
            Self::Other => NoteType::Other,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoteSort {
    Title,
    CreatedAt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "NoteBand")]
pub enum Band {
    Upcoming,
    Today,
    Week,
    Month,
    Earlier,
}

/// NOTES-B06: where a note sits in the list, by how long ago it was.
pub fn band_of(note_date: Date, today: Date) -> Band {
    if note_date > today {
        Band::Upcoming
    } else if note_date == today {
        Band::Today
    } else if note_date >= today.saturating_sub(6.days()) {
        Band::Week
    } else if note_date >= today.saturating_sub(30.days()) {
        Band::Month
    } else {
        Band::Earlier
    }
}

/// NOTES-B04: the title, then the words of the body without their Markdown, then the tags.
pub fn search_text(title: &str, content: Option<&str>, tags: &[String]) -> String {
    format!(
        "{}\n{}\n{}",
        normalize(title.trim()),
        normalize(&content.map(plain_text).unwrap_or_default()),
        normalize(&tags.join(" "))
    )
}

/// Minimal person projection for mention matching (avoids loading full `Person` rows with 50KB notes).
#[derive(Clone, Debug, laravel::db::FromRow)]
pub struct MentionTarget {
    pub id: Uuid,
    pub full_name: String,
}

/// NOTES-B08: the people a note's content mentions. A mention is `@` and a person's whole name with
/// no letter or digit after it; at one `@` the longest name wins, so `@Ali Hassan` is not also Ali.
pub fn mentioned(content: &str, people: &[MentionTarget]) -> Vec<Uuid> {
    let prose = prose(content);
    let mut found = Vec::new();

    let names: Vec<&str> = people.iter().map(|person| person.full_name.as_str()).collect();

    for (at, _) in prose.match_indices('@') {
        if let Some(name) = markdown::named(&prose[at + 1..], &names) {
            found.extend(
                people
                    .iter()
                    .filter(|person| person.full_name == name)
                    .map(|person| person.id),
            );
        }
    }

    found.sort();
    found.dedup();

    found
}
