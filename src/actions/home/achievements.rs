use std::collections::BTreeMap;

use laravel::db::{self, Condition};
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;

use crate::models::{Committee, CommitteeDecision, DecisionStatus, Task, TaskStatus, ViewerScope};
use crate::support::tasks::timezone;

#[derive(Debug, Default, Serialize)]
pub struct Counts {
    tasks: usize,
    delegated: usize,
    decisions: usize,
}

#[derive(Debug, Serialize)]
pub struct History {
    start: Date,
    days: BTreeMap<Date, Counts>,
}

#[derive(Serialize)]
pub struct Work {
    id: Uuid,
    title: String,
    committee_id: Option<Uuid>,
    delegated: bool,
}

#[derive(Serialize)]
pub struct Day {
    date: Date,
    items: Vec<Work>,
}

fn start(today: Date) -> Date {
    today.first_of_month().saturating_sub(2.months())
}

fn window(first: Date, last: Date, zone: &str) -> laravel::Result<(Timestamp, Timestamp)> {
    let midnight = |date: Date| date.at(0, 0, 0, 0).in_tz(zone).map(|local| local.timestamp());
    Ok((midnight(first)?, midnight(last.saturating_add(1.day()))?))
}

fn completed(from: Timestamp, until: Timestamp) -> Condition {
    Task::live()
        & Task::top_level()
        & Task::status.eq(TaskStatus::Completed)
        & Task::completed_at.ge(from)
        & Task::completed_at.lt(until)
}

fn implemented(from: Timestamp, until: Timestamp, viewer: Option<ViewerScope>) -> Condition {
    let visible = Committee::query()
        .filter(Committee::live())
        .filter(Committee::visible_to(viewer))
        .select_column(Committee::id);
    CommitteeDecision::live()
        & CommitteeDecision::committee_id.is_in(visible)
        & CommitteeDecision::status.eq(DecisionStatus::Implemented)
        & CommitteeDecision::implemented_at.ge(from)
        & CommitteeDecision::implemented_at.lt(until)
}

/// HOME-B19: read only the completion time and assignment for three months. Titles are loaded for one day.
pub async fn history(today: Date, viewer: Option<ViewerScope>, person: Option<Uuid>) -> laravel::Result<History> {
    let zone = timezone();
    let start = start(today);
    let (from, until) = window(start, today, &zone)?;
    let tasks: Vec<(Timestamp, Option<Uuid>)> = db::table("tasks")
        .filter(completed(from, until))
        .filter(Task::directly_visible_to(viewer))
        .select((Task::completed_at, Task::owner_id))
        .get()
        .await?;
    let decisions: Vec<Timestamp> = db::table("committee_decisions")
        .filter(implemented(from, until, viewer))
        .select([CommitteeDecision::implemented_at])
        .get()
        .await?;

    let mut days = BTreeMap::<Date, Counts>::new();
    for (at, owner) in tasks {
        let day = days.entry(at.in_tz(&zone)?.date()).or_default();
        if owner.is_some() && owner != person {
            day.delegated += 1;
        } else {
            day.tasks += 1;
        }
    }
    for at in decisions {
        days.entry(at.in_tz(&zone)?.date()).or_default().decisions += 1;
    }
    Ok(History { start, days })
}

pub async fn detail(
    date: Option<Date>,
    today: Date,
    viewer: Option<ViewerScope>,
    person: Option<Uuid>,
) -> laravel::Result<Option<Day>> {
    let Some(date) = date.filter(|d| *d >= start(today) && *d <= today) else {
        return Ok(None);
    };
    let (from, until) = window(date, date, &timezone())?;
    let tasks: Vec<(Uuid, String, Option<Uuid>)> = db::table("tasks")
        .filter(completed(from, until))
        .filter(Task::directly_visible_to(viewer))
        .select((Task::id, Task::title, Task::owner_id))
        .order_by(Task::completed_at.desc())
        .get()
        .await?;
    let decisions: Vec<(Uuid, String, Uuid)> = db::table("committee_decisions")
        .filter(implemented(from, until, viewer))
        .select((
            CommitteeDecision::id,
            CommitteeDecision::title,
            CommitteeDecision::committee_id,
        ))
        .order_by(CommitteeDecision::implemented_at.desc())
        .get()
        .await?;
    let mut items: Vec<Work> = tasks
        .into_iter()
        .map(|(id, title, owner)| Work {
            id,
            title,
            committee_id: None,
            delegated: owner.is_some() && owner != person,
        })
        .collect();
    items.extend(decisions.into_iter().map(|(id, title, committee_id)| Work {
        id,
        title,
        committee_id: Some(committee_id),
        delegated: false,
    }));
    Ok(Some(Day { date, items }))
}
