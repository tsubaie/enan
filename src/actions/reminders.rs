use std::collections::HashMap;

use laravel::str::Uuid;
use laravel::stream::TryStreamExt;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};

use crate::actions::notifications::{emit, emit_to_users};
use crate::actions::settings;
use crate::models::{Kpi, KpiReading, Notification, NotificationKind, NotificationSubject, Person, Task};
use crate::support::kpis::Period;
use crate::support::settings::TIMEZONE;
use crate::support::tasks::END_OF_DAY_HOUR;

const CHUNK_SIZE: u64 = 200;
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
    let local = laravel::now().in_tz(&zone)?;
    let today = local.date();
    let past_cutoff = local.hour() >= END_OF_DAY_HOUR;
    let from = today.saturating_sub(LATE_DAYS.days());

    wake_snoozed(today).await?;

    let earliest = midnight(from, &zone)?;
    let mut pages = Task::query()
        .filter(Task::active(today) & Task::owner_id.is_not_null() & Task::due_date.ge(from) & Task::due_date.le(today))
        .chunk_by_id(CHUNK_SIZE);

    while let Some(owned) = pages.try_next().await? {
        let owner_ids: Vec<Uuid> = owned.iter().filter_map(|task| task.owner_id).collect();
        let task_ids: Vec<Uuid> = owned.iter().map(|task| task.id).collect();
        let owner_users = owner_user_map(&owner_ids).await?;
        let user_ids: Vec<Uuid> = owner_users.values().copied().collect();

        let mut latest_reminded: HashMap<(NotificationKind, Uuid, Uuid), Timestamp> = HashMap::new();
        if !user_ids.is_empty() {
            let existing = Notification::query()
                .filter(
                    Notification::kind.is_in([NotificationKind::TaskDueToday, NotificationKind::TaskOverdue])
                        & Notification::subject_id.is_in(&task_ids)
                        & Notification::user_id.is_in(&user_ids)
                        & Notification::created_at.ge(earliest),
                )
                .get()
                .await?;

            for row in existing {
                latest_reminded
                    .entry((row.kind, row.subject_id, row.user_id))
                    .and_modify(|at| *at = (*at).max(row.created_at))
                    .or_insert(row.created_at);
            }
        }

        for task in owned {
            let (Some(owner), Some(due)) = (task.owner_id, task.due_date) else {
                continue;
            };
            let Some(&user_id) = owner_users.get(&owner) else {
                continue;
            };
            let (kind, since) = match due == today && !past_cutoff {
                true => (NotificationKind::TaskDueToday, today),
                false => (NotificationKind::TaskOverdue, from),
            };
            let cutoff = midnight(since, &zone)?;

            if latest_reminded
                .get(&(kind, task.id, user_id))
                .is_some_and(|at| *at >= cutoff)
            {
                continue;
            }

            emit(None, kind, (NotificationSubject::Task, task.id), &[owner]).await?;
        }
    }

    Ok(())
}

/// KPIS-B30: once a period, the owner of a KPI with no reading dated inside it is told so.
pub async fn kpis() -> laravel::Result<()> {
    let zone = zone().await?;
    let today = laravel::now().in_tz(&zone)?.date();

    let mut pages = Kpi::query()
        .filter(Kpi::live() & Kpi::reminders_enabled.eq(true) & Kpi::owner_id.is_not_null())
        .chunk_by_id(CHUNK_SIZE);

    while let Some(reminding) = pages.try_next().await? {
        let candidates: Vec<(Kpi, Uuid, Date)> = reminding
            .into_iter()
            .filter_map(|kpi| {
                let owner = kpi.owner_id?;
                let months = 12 / kpi.frequency.periods_per_year();
                let period = Period::of(today, kpi.frequency);
                let month = i8::try_from((period.period - 1) * months + 1).ok()?;
                let opens = today.first_of_year().saturating_add(i64::from(month - 1).months());

                Some((kpi, owner, opens))
            })
            .collect();

        let Some(min_opens) = candidates.iter().map(|(_, _, opens)| *opens).min() else {
            continue;
        };

        let kpi_ids: Vec<Uuid> = candidates.iter().map(|(kpi, _, _)| kpi.id).collect();
        let owner_ids: Vec<Uuid> = candidates.iter().map(|(_, owner, _)| *owner).collect();
        let owner_users = owner_user_map(&owner_ids).await?;
        let user_ids: Vec<Uuid> = owner_users.values().copied().collect();

        let mut latest_reading: HashMap<Uuid, Date> = HashMap::new();
        for reading in KpiReading::query()
            .filter(
                KpiReading::kpi_id.is_in(&kpi_ids)
                    & KpiReading::live()
                    & KpiReading::reading_date.ge(min_opens)
                    & KpiReading::reading_date.le(today),
            )
            .get()
            .await?
        {
            latest_reading
                .entry(reading.kpi_id)
                .and_modify(|date| *date = (*date).max(reading.reading_date))
                .or_insert(reading.reading_date);
        }

        let mut latest_reminded: HashMap<(Uuid, Uuid), Timestamp> = HashMap::new();
        if !user_ids.is_empty() {
            let earliest = midnight(min_opens, &zone)?;
            let existing = Notification::query()
                .filter(
                    Notification::kind.eq(NotificationKind::KpiReadingDue)
                        & Notification::subject_id.is_in(&kpi_ids)
                        & Notification::user_id.is_in(&user_ids)
                        & Notification::created_at.ge(earliest),
                )
                .get()
                .await?;

            for row in existing {
                latest_reminded
                    .entry((row.subject_id, row.user_id))
                    .and_modify(|at| *at = (*at).max(row.created_at))
                    .or_insert(row.created_at);
            }
        }

        for (kpi, owner, opens) in candidates {
            let Some(&user_id) = owner_users.get(&owner) else {
                continue;
            };
            let read = latest_reading.get(&kpi.id).is_some_and(|date| *date >= opens);
            let cutoff = midnight(opens, &zone)?;
            let reminded = (kpi.last_reminded_at.is_some_and(|at| at >= opens)
                && kpi.last_reminded_owner_id == Some(owner))
                || latest_reminded.get(&(kpi.id, user_id)).is_some_and(|at| *at >= cutoff);

            if read || reminded {
                continue;
            }

            emit(
                None,
                NotificationKind::KpiReadingDue,
                (NotificationSubject::Kpi, kpi.id),
                &[owner],
            )
            .await?;
            Kpi::query()
                .filter(Kpi::id.eq(kpi.id))
                .update()
                .last_reminded_at(today)
                .last_reminded_owner_id(owner)
                .await?;
        }
    }

    Ok(())
}

async fn wake_snoozed(today: Date) -> laravel::Result<()> {
    let mut pages = Task::query()
        .filter(Task::open() & Task::top_level() & Task::snoozed_until.le(today))
        .chunk_by_id(CHUNK_SIZE);

    while let Some(waking) = pages.try_next().await? {
        let owner_ids: Vec<Uuid> = waking.iter().filter_map(|task| task.owner_id).collect();
        let owner_users = if owner_ids.is_empty() {
            HashMap::new()
        } else {
            owner_user_map(&owner_ids).await?
        };

        for task in waking {
            let cleared = Task::query()
                .filter(Task::id.eq(task.id) & Task::snoozed_until.le(today))
                .update()
                .snoozed_until(None::<Date>)
                .snoozed_by(None::<Uuid>)
                .await?;

            if cleared == 0 {
                continue;
            }

            let mut users = Vec::new();
            if let Some(user_id) = task.snoozed_by {
                users.push(user_id);
            }
            if let Some(owner) = task.owner_id
                && let Some(&user_id) = owner_users.get(&owner)
            {
                users.push(user_id);
            }

            emit_to_users(
                None,
                NotificationKind::TaskSnoozeEnded,
                (NotificationSubject::Task, task.id),
                &users,
            )
            .await?;
        }
    }

    Ok(())
}

async fn owner_user_map(owner_ids: &[Uuid]) -> laravel::Result<HashMap<Uuid, Uuid>> {
    Ok(Person::query()
        .filter(Person::live() & Person::id.is_in(owner_ids) & Person::user_id.is_not_null())
        .get()
        .await?
        .into_iter()
        .filter_map(|person| person.user_id.map(|user_id| (person.id, user_id)))
        .collect())
}

/// ADMIN-B07: a job carries no request, so the workspace's time zone is read from its setting.
async fn zone() -> laravel::Result<String> {
    settings::text(TIMEZONE).await
}

fn midnight(day: Date, zone: &str) -> laravel::Result<Timestamp> {
    Ok(day.at(0, 0, 0, 0).in_tz(zone)?.timestamp())
}
