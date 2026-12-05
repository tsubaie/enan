use laravel::prelude::Enum;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::config::workspace::Workspace;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Band {
    Overdue,
    Today,
    Week,
    Later,
    Nodate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskView {
    Inbox,
    Next,
    Waiting,
    Someday,
    Today,
    Overdue,
    Upcoming,
    Completed,
    Trash,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TaskSort {
    DueDate,
    Priority,
    Title,
    CreatedAt,
    UpdatedAt,
}

pub fn band_of(completed: bool, due_date: Option<Date>, today: Date) -> Option<Band> {
    if completed {
        return None;
    }

    Some(match due_date {
        None => Band::Nodate,
        Some(due) if due < today => Band::Overdue,
        Some(due) if due == today => Band::Today,
        Some(due) if due <= today.saturating_add(7.days()) => Band::Week,
        Some(_) => Band::Later,
    })
}

pub fn today() -> laravel::Result<Date> {
    let config = laravel::config();
    let workspace = config.section::<Workspace>();

    Ok(laravel::now().in_tz(&workspace.timezone)?.date())
}

pub fn search_text(title: &str, description: Option<&str>) -> String {
    format!(
        "{}\n{}",
        normalize(title),
        description.map(normalize).unwrap_or_default()
    )
}

pub fn normalize(text: &str) -> String {
    // NFKC first: presentation forms and full-width letters become the letters people type...
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|letter| !matches!(letter, '\u{064b}'..='\u{0670}' | '\u{0640}'))
        .map(|letter| match letter {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            other => other,
        })
        .collect()
}
