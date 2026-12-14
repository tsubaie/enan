use laravel::db::{self, Condition};
use laravel::str::Uuid;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use serde::Serialize;

use super::{TaskQuery, TaskRow, in_view, list_page};
use crate::actions::people::Assignee;
use crate::models::{Person, Task, ViewerScope};
use crate::support::tasks::{TaskView, overdue_before, past_cutoff};

const SHOWN: usize = 5;
const STALE_DAYS: i64 = 30;

/// HOME-B01, B09, B10, B14: what the tasks module tells Home.
#[derive(Debug, Serialize)]
pub struct TaskHome {
    pub overdue: Band,
    pub today: Band,
    pub week: Vec<Day>,
    pub waiting: Waiting,
}

#[derive(Debug, Serialize)]
pub struct Band {
    pub count: u64,
    /// HOME-B09: how much of the band is a month or more late.
    pub stale: u64,
    pub items: Vec<TaskRow>,
}

#[derive(Debug, Serialize)]
pub struct Day {
    pub date: Date,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct Waiting {
    pub count: u64,
    pub holders: Vec<Holder>,
}

/// HOME-B10: one person holding waiting work; `person` is none for the work nobody holds.
#[derive(Debug, Serialize)]
pub struct Holder {
    pub person: Option<Assignee>,
    pub count: i64,
    pub earliest: Option<Date>,
    pub late: i64,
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

    Ok(TaskHome {
        overdue: Band { stale, ..overdue },
        today: band(TaskView::All, Some(today), viewer).await?,
        week: week(today, past_cutoff, viewer).await?,
        waiting: waiting(today, past_cutoff, viewer).await?,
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
    let page = list_page(&query, SHOWN as u64).await?;
    let count = page.total();

    Ok(Band {
        count,
        stale: 0,
        items: page.into_items(),
    })
}

/// HOME-B14: today and the six days after it, each with the open top-level work due on it.
async fn week(today: Date, past_cutoff: bool, viewer: Option<ViewerScope>) -> laravel::Result<Vec<Day>> {
    let last = today.saturating_add(6.days());
    let due: Vec<(Date, i64)> = db::table("tasks")
        .filter(in_view(TaskView::All, today, past_cutoff) & Task::due_date.between(today, last))
        .filter(Task::directly_visible_to(viewer))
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

/// HOME-B10: the most overdue commitments first, then the work no one living holds as one last entry.
async fn waiting(today: Date, past_cutoff: bool, viewer: Option<ViewerScope>) -> laravel::Result<Waiting> {
    let living = || Person::query().filter(Person::live()).select_column(Person::id);
    let waiting = in_view(TaskView::Waiting, today, past_cutoff);
    let visible = Task::directly_visible_to(viewer);
    let late_before = overdue_before(today, past_cutoff);
    let late = db::raw!("count(*) filter (where due_date < {late_before})");

    let held: Vec<(Uuid, i64, Option<Date>, i64)> = db::table("tasks")
        .filter(waiting.clone() & Task::owner_id.is_in(living()))
        .filter(visible.clone())
        .select((Task::owner_id, db::col("*").count(), Task::due_date.min(), late.clone()))
        .group_by([Task::owner_id])
        .order_by(db::raw!("-count(*) filter (where due_date < {late_before})"))
        .order_by(db::col("*").count().desc())
        .order_by(Task::owner_id)
        .limit(SHOWN as u64)
        .get()
        .await?;
    let unheld: Option<(i64, Option<Date>, i64)> = db::table("tasks")
        .filter(waiting.clone() & unheld(living()))
        .filter(visible.clone())
        .select((db::col("*").count(), Task::due_date.min(), late))
        .first()
        .await?;

    let mut people = Person::query()
        .filter(Person::id.is_in(held.iter().map(|(id, ..)| *id).collect::<Vec<_>>()))
        .get()
        .await?;
    let mut holders: Vec<Holder> = held
        .into_iter()
        .filter_map(|(id, count, earliest, late)| {
            let at = people.iter().position(|person| person.id == id)?;

            Some(Holder {
                person: Some(people.swap_remove(at).into()),
                count,
                earliest,
                late,
            })
        })
        .collect();
    if let Some((count, earliest, late)) = unheld.filter(|(count, ..)| *count > 0) {
        holders.push(Holder {
            person: None,
            count,
            earliest,
            late,
        });
    }

    Ok(Waiting {
        count: Task::query().filter(waiting).filter(visible).count().await?,
        holders,
    })
}

/// An owner in the trash keeps the task (TASKS-I06) but is no one the reader can chase.
fn unheld(living: db::Builder) -> Condition {
    Task::owner_id.is_null() | !Task::owner_id.is_in(living)
}
