use laravel::db::{self, Condition};
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use super::{TaskQuery, TaskRow, in_view, list_page, ordered};
use crate::models::{Note, Task, TaskStatus, ViewerScope};
use crate::support::json_schema;
use crate::support::tasks::{TaskView, past_cutoff};

/// HOME-B15: a panel scrolls through its rows; past these, View all has the rest.
const SHOWN: usize = 20;
const STALE_DAYS: i64 = 30;
/// MOBILE-B16: the days' own counts say when there are more.
const WEEK_SHOWN: u64 = 100;

/// HOME-B01, B09, B10, B14: what the tasks module tells Home.
#[derive(Debug, Serialize, JsonSchema)]
pub struct TaskHome {
    pub overdue: Band,
    pub today: Band,
    /// HOME-B19: top-level tasks due today that are already completed.
    pub done_today: u64,
    pub week: Vec<Day>,
    pub waiting: Waiting,
}

#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "TaskSection")]
pub struct Band {
    pub count: u64,
    /// HOME-B09: how much of the band is a month or more late.
    pub stale: u64,
    pub items: Vec<TaskRow>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Day {
    #[schemars(with = "json_schema::Day")]
    pub date: Date,
    pub count: i64,
}

/// HOME-B10: open top-level tasks waiting on others, ordered by urgency (overdue and soonest due first).
#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "WaitingTasks")]
pub struct Waiting {
    pub count: u64,
    pub items: Vec<TaskRow>,
}

pub async fn home(today: Date, viewer: Option<ViewerScope>) -> laravel::Result<TaskHome> {
    let past_cutoff = past_cutoff()?;
    let overdue = band(TaskView::Overdue, None, viewer).await?;
    let stale = Task::query()
        .filter(
            in_view(TaskView::Overdue, today, past_cutoff) & Task::due_date.lt(today.saturating_sub(STALE_DAYS.days())),
        )
        .filter(Task::directly_visible_to(viewer))
        .count()
        .await?;
    let done_today = Task::query()
        .filter(Task::live() & Task::top_level() & Task::status.eq(TaskStatus::Completed) & Task::due_date.eq(today))
        .filter(Task::directly_visible_to(viewer))
        .count()
        .await?;
    let waiting = band(TaskView::Waiting, None, viewer).await?;

    Ok(TaskHome {
        overdue: Band { stale, ..overdue },
        today: band(TaskView::All, Some(today), viewer).await?,
        done_today,
        week: week(today, past_cutoff, viewer).await?,
        waiting: Waiting {
            count: waiting.count,
            items: waiting.items,
        },
    })
}

async fn band(view: TaskView, due: Option<Date>, viewer: Option<ViewerScope>) -> laravel::Result<Band> {
    let query = TaskQuery {
        view,
        search: None,
        sort: None,
        priority: None,
        due,
        owner: None,
        committee: None,
        viewer,
    };
    let page = list_page(&query, SHOWN as u64, Some(1)).await?;
    let count = page.total();

    Ok(Band {
        count,
        stale: 0,
        items: page.into_items(),
    })
}

/// HOME-B14: the open top-level work due today and in the six days after it.
fn due_this_week(today: Date, past_cutoff: bool, viewer: Option<ViewerScope>) -> Condition {
    let due =
        in_view(TaskView::All, today, past_cutoff) & Task::due_date.between(today, today.saturating_add(6.days()));

    match Task::directly_visible_to(viewer) {
        Some(visible) => due & visible,
        None => due,
    }
}

/// MOBILE-B16: the tasks that `week` counts, the nearest first.
pub async fn week_tasks(today: Date, viewer: Option<ViewerScope>) -> laravel::Result<Vec<TaskRow>> {
    let past_cutoff = past_cutoff()?;
    let rows = Task::query().filter(due_this_week(today, past_cutoff, viewer));
    let tasks = ordered(rows, TaskView::All, None)
        .with((Task::owner, Task::committee))
        .with_where(Task::source_note, Note::visible_to(viewer))
        .with_count((Task::subtasks, Task::done_subtasks))
        .limit(WEEK_SHOWN)
        .get()
        .await?;

    Ok(tasks
        .into_iter()
        .map(|task| TaskRow::listed(task, today, past_cutoff, viewer))
        .collect())
}

/// HOME-B14: each day of the week with how much is due on it.
async fn week(today: Date, past_cutoff: bool, viewer: Option<ViewerScope>) -> laravel::Result<Vec<Day>> {
    let due: Vec<(Date, i64)> = db::table("tasks")
        .filter(due_this_week(today, past_cutoff, viewer))
        .select((Task::due_date, db::col("*").count()))
        .group_by([Task::due_date])
        .get()
        .await?;

    Ok((0..7)
        .map(|offset| today.saturating_add(offset.days()))
        .map(|date| Day {
            date,
            count: due.iter().find(|(day, _)| *day == date).map_or(0, |(_, count)| *count),
        })
        .collect())
}
