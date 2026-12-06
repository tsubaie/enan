use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};

use crate::actions::notifications::{emit, reminded_since};
use crate::actions::settings;
use crate::models::{Kpi, KpiReading, NotificationKind, NotificationSubject, Task};
use crate::support::kpis::Period;
use crate::support::settings::TIMEZONE;

/// The hour of the workspace's day from which the reminders go out.
const HOUR: i8 = 4;
/// NOTIF-B19: how far back a late task is still news; the time a read line is kept (NOTIF-B13).
const LATE_DAYS: i64 = 30;

/// The schedule runs on UTC, so it asks every hour whether the workspace's morning has come. Every
/// hour after it asks again and writes nothing more, so an hour the scheduler missed is caught up.
pub async fn is_due() -> laravel::Result<bool> {
    Ok(laravel::now().in_tz(&zone().await?)?.hour() >= HOUR)
}

/// NOTIF-B18, B19: an open task's owner hears on the day it is due, and once when it is late. A
/// task already told of is skipped, so running this twice writes nothing more.
pub async fn tasks() -> laravel::Result<()> {
    let zone = zone().await?;
    let today = laravel::now().in_tz(&zone)?.date();
    let from = today.saturating_sub(LATE_DAYS.days());

    let owned = Task::query()
        .filter(Task::open() & Task::owner_id.is_not_null() & Task::due_date.ge(from) & Task::due_date.le(today))
        .order_by(Task::id)
        .get()
        .await?;

    for task in owned {
        let (Some(owner), Some(due)) = (task.owner_id, task.due_date) else {
            continue;
        };
        let (kind, since) = match due == today {
            true => (NotificationKind::TaskDueToday, today),
            false => (NotificationKind::TaskOverdue, from),
        };

        if !reminded_since(kind, task.id, owner, midnight(since, &zone)?).await? {
            emit(None, kind, (NotificationSubject::Task, task.id), &[owner]).await?;
        }
    }

    Ok(())
}

/// KPIS-B30: once a period, the owner of a KPI with no reading dated inside it is told so.
pub async fn kpis() -> laravel::Result<()> {
    let zone = zone().await?;
    let today = laravel::now().in_tz(&zone)?.date();

    let reminding = Kpi::query()
        .filter(Kpi::live() & Kpi::reminders_enabled.eq(true) & Kpi::owner_id.is_not_null())
        .order_by(Kpi::id)
        .get()
        .await?;

    for kpi in reminding {
        let Some(owner) = kpi.owner_id else { continue };
        let months = 12 / kpi.frequency.periods_per_year();
        let period = Period::of(today, kpi.frequency);
        let Ok(month) = i8::try_from((period.period - 1) * months + 1) else {
            continue;
        };
        let opens = today.first_of_year().saturating_add(i64::from(month - 1).months());

        let read = KpiReading::query()
            .filter(
                KpiReading::kpi_id.eq(kpi.id)
                    & KpiReading::live()
                    & KpiReading::reading_date.ge(opens)
                    & KpiReading::reading_date.le(today),
            )
            .exists()
            .await?;
        if read || reminded_since(NotificationKind::KpiReadingDue, kpi.id, owner, midnight(opens, &zone)?).await? {
            continue;
        }

        emit(
            None,
            NotificationKind::KpiReadingDue,
            (NotificationSubject::Kpi, kpi.id),
            &[owner],
        )
        .await?;
    }

    Ok(())
}

/// ADMIN-B07: a job carries no request, so the workspace's time zone is read from its setting.
async fn zone() -> laravel::Result<String> {
    settings::text(TIMEZONE).await
}

fn midnight(day: Date, zone: &str) -> laravel::Result<Timestamp> {
    Ok(day.at(0, 0, 0, 0).in_tz(zone)?.timestamp())
}
