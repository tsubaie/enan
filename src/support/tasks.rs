use laravel::prelude::Enum;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::config::workspace::Workspace;
pub use crate::support::search::normalize;

/// Tasks due today become overdue at 18:00 (6:00 PM) in the workspace time zone.
pub const END_OF_DAY_HOUR: i8 = 18;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "TaskBand")]
pub enum Band {
    Overdue,
    Today,
    Week,
    Later,
    Nodate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskView {
    Inbox,
    Next,
    Waiting,
    Someday,
    Today,
    Overdue,
    Upcoming,
    Snoozed,
    Completed,
    Closed,
    Trash,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskSort {
    DueDate,
    Priority,
    Title,
    CreatedAt,
    UpdatedAt,
}

pub fn band_of(finished: bool, due_date: Option<Date>, today: Date, past_cutoff: bool) -> Option<Band> {
    if finished {
        return None;
    }

    Some(match due_date {
        None => Band::Nodate,
        Some(due) if due < today || (due == today && past_cutoff) => Band::Overdue,
        Some(due) if due == today => Band::Today,
        Some(due) if due <= today.saturating_add(7.days()) => Band::Week,
        Some(_) => Band::Later,
    })
}

pub fn timezone() -> String {
    // ADMIN-B07: the workspace's time zone is a setting; a request carries it. Outside a request
    // (a job, a command) the server's own setting stands.
    if let Some(zone) = laravel::context::get_hidden::<String>(crate::support::settings::TIMEZONE) {
        return zone;
    }

    let config = laravel::config();
    let workspace = config.section::<Workspace>();

    workspace.timezone.clone()
}

pub fn today() -> laravel::Result<Date> {
    Ok(laravel::now().in_tz(&timezone())?.date())
}

pub fn past_cutoff() -> laravel::Result<bool> {
    Ok(laravel::now().in_tz(&timezone())?.hour() >= END_OF_DAY_HOUR)
}

/// Exclusive upper bound for overdue `due_date` filters (`due_date < overdue_before`).
pub fn overdue_before(today: Date, past_cutoff: bool) -> Date {
    match past_cutoff {
        true => today.saturating_add(1.days()),
        false => today,
    }
}

pub fn search_text(title: &str, description: Option<&str>) -> String {
    format!(
        "{}\n{}",
        normalize(title),
        description.map(normalize).unwrap_or_default()
    )
}
