use laravel::prelude::Enum;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::models::NoteType;
use crate::support::markdown::plain_text;
use crate::support::search::normalize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NoteSort {
    Title,
    CreatedAt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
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
