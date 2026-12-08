use std::collections::HashMap;

use laravel::db::{self, Builder};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::task;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::models::{Kpi, Note, Notification, NotificationKind, NotificationSubject, Person, Task, User};

/// NOTIF-B09: the page reads this many lines and shows them a screen at a time.
const FEED: u64 = 100;
/// NOTIF-B07: the bell shows this many, unread first.
const PREVIEW: u64 = 10;
/// NOTIF-B13: how long a line is kept, by whether it was read.
const READ_DAYS: i64 = 30;
const UNREAD_DAYS: i64 = 180;

/// NOTIF-B10: the kinds the page's filter offers together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum KindGroup {
    #[default]
    All,
    Tasks,
    Notes,
    Kpis,
    Comments,
}

impl KindGroup {
    fn kinds(self) -> &'static [NotificationKind] {
        use NotificationKind::{
            CommentMentioned, KpiOffTarget, KpiReadingDue, NoteMentioned, TaskAssigned, TaskDueToday, TaskOverdue,
            TaskSnoozeEnded,
        };

        match self {
            Self::All => &[
                TaskAssigned,
                TaskDueToday,
                TaskOverdue,
                TaskSnoozeEnded,
                NoteMentioned,
                CommentMentioned,
                KpiOffTarget,
                KpiReadingDue,
            ],
            Self::Tasks => &[TaskAssigned, TaskDueToday, TaskOverdue, TaskSnoozeEnded],
            Self::Notes => &[NoteMentioned],
            Self::Kpis => &[KpiOffTarget, KpiReadingDue],
            Self::Comments => &[CommentMentioned],
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FeedQuery {
    pub unread: bool,
    pub group: KindGroup,
}

#[derive(Debug, Serialize)]
pub struct Notice {
    pub id: Uuid,
    pub kind: NotificationKind,
    /// The record's name as it is now, not as it was when the line was written.
    pub title: String,
    pub actor: Option<String>,
    pub created_at: Timestamp,
    pub read: bool,
}

#[derive(Debug, Serialize)]
pub struct Feed {
    pub items: Vec<Notice>,
    /// Every unread line, whatever the filter: the bell's number.
    pub unread: u64,
    /// The lines the filter matches, up to as many as the page reads.
    pub total: u64,
}

/// NOTIF-B01..B03: a line for each of these people who is a member, except whoever caused it. A line
/// still unread is brought to the top again rather than written twice, so this is safe to run twice.
pub async fn emit(
    actor: Option<Uuid>,
    kind: NotificationKind,
    subject: (NotificationSubject, Uuid),
    people: &[Uuid],
) -> laravel::Result<()> {
    let linked: Vec<Uuid> = Person::query()
        .filter(Person::live() & Person::id.is_in(people) & Person::user_id.is_not_null())
        .get()
        .await?
        .into_iter()
        .filter_map(|person| person.user_id)
        .collect();

    emit_to_users(actor, kind, subject, &linked).await
}

/// NOTIF-B01..B03: a line for each active member in `users`, except whoever caused it.
pub async fn emit_to_users(
    actor: Option<Uuid>,
    kind: NotificationKind,
    subject: (NotificationSubject, Uuid),
    users: &[Uuid],
) -> laravel::Result<()> {
    if users.is_empty() {
        return Ok(());
    }

    let (subject_type, subject_id) = subject;

    for user_id in active_users(users, actor).await? {
        let refreshed = Notification::query()
            .filter(
                Notification::user_id.eq(user_id)
                    & Notification::kind.eq(kind)
                    & Notification::subject_id.eq(subject_id)
                    & Notification::read_at.is_null(),
            )
            .update()
            .actor_id(actor)
            .created_at(laravel::now())
            .await?;

        if refreshed > 0 {
            continue;
        }

        let written = create!(Notification {
            user_id: user_id,
            kind: kind,
            subject_type: subject_type,
            subject_id: subject_id,
            actor_id: actor,
        })
        .await;

        // Two changes at once: the other one wrote the line.
        if let Err(error) = written
            && !db::is_unique_violation(&error)
        {
            return Err(error);
        }
    }

    Ok(())
}

pub async fn feed(user: &User, query: FeedQuery) -> laravel::Result<Feed> {
    let lines = || {
        let lines = shown(user.id).filter(Notification::kind.is_in(query.group.kinds()));

        match query.unread {
            true => lines.filter(Notification::read_at.is_null()),
            false => lines,
        }
    };

    let rows = lines()
        .order_by(Notification::created_at.desc())
        .order_by(Notification::id.desc())
        .limit(FEED)
        .with(Notification::actor)
        .get()
        .await?;

    Ok(Feed {
        items: notices(rows).await?,
        unread: unread_count(user.id).await?,
        total: lines().count().await?.min(FEED),
    })
}

pub async fn preview(user: Uuid) -> laravel::Result<Vec<Notice>> {
    let rows = shown(user)
        .order_by(db::raw!("read_at is not null"))
        .order_by(Notification::created_at.desc())
        .order_by(Notification::id.desc())
        .limit(PREVIEW)
        .with(Notification::actor)
        .get()
        .await?;

    notices(rows).await
}

pub async fn unread_count(user: Uuid) -> laravel::Result<u64> {
    shown(user).filter(Notification::read_at.is_null()).count().await
}

pub async fn mark_read(notification: &Notification) -> laravel::Result<()> {
    Notification::query()
        .filter(Notification::id.eq(notification.id) & Notification::read_at.is_null())
        .update()
        .read_at(laravel::now())
        .await?;

    Ok(())
}

pub async fn mark_all_read(user: &User, group: KindGroup) -> laravel::Result<()> {
    Notification::query()
        .filter(
            Notification::user_id.eq(user.id)
                & Notification::kind.is_in(group.kinds())
                & Notification::read_at.is_null(),
        )
        .update()
        .read_at(laravel::now())
        .await?;

    Ok(())
}

/// NOTIF-B12: what a line asked for was done, so it is read for everyone who had it.
pub async fn clear(kinds: &[NotificationKind], subject_id: Uuid) -> laravel::Result<()> {
    Notification::query()
        .filter(
            Notification::subject_id.eq(subject_id) & Notification::kind.is_in(kinds) & Notification::read_at.is_null(),
        )
        .update()
        .read_at(laravel::now())
        .await?;

    Ok(())
}

/// NOTIF-B13.
pub async fn purge_expired() -> laravel::Result<u64> {
    let now = laravel::now();

    Notification::query()
        .filter(
            Notification::read_at.lt(now.minus(READ_DAYS.days()))
                | (Notification::read_at.is_null() & Notification::created_at.lt(now.minus(UNREAD_DAYS.days()))),
        )
        .delete()
        .await
}

/// NOTIF-B01: only a member that can still sign in is told, and never of their own doing.
async fn active_users(users: &[Uuid], actor: Option<Uuid>) -> laravel::Result<Vec<Uuid>> {
    Ok(User::query()
        .filter(User::id.is_in(users) & User::is_active.eq(true))
        .get()
        .await?
        .into_iter()
        .map(|user| user.id)
        .filter(|id| Some(*id) != actor)
        .collect())
}

/// NOTIF-B06: a line about a record in the trash is neither shown nor counted; it returns with the record.
fn shown(user: Uuid) -> Builder<Notification> {
    Notification::query()
        .filter(Notification::user_id.eq(user))
        .filter(db::raw!(
            "case subject_type \
             when 'task' then exists (select 1 from tasks where tasks.id = subject_id and tasks.deleted_at is null) \
             when 'note' then exists (select 1 from notes where notes.id = subject_id and notes.deleted_at is null) \
             when 'kpi' then exists (select 1 from kpis where kpis.id = subject_id and kpis.deleted_at is null) \
             when 'person' then exists (select 1 from people where people.id = subject_id and people.deleted_at is null) \
             else false end"
        ))
}

async fn notices(rows: Vec<Notification>) -> laravel::Result<Vec<Notice>> {
    let of = |subject: NotificationSubject| -> Vec<Uuid> {
        rows.iter()
            .filter(|row| row.subject_type == subject)
            .map(|row| row.subject_id)
            .collect()
    };

    let task_ids = of(NotificationSubject::Task);
    let note_ids = of(NotificationSubject::Note);
    let kpi_ids = of(NotificationSubject::Kpi);
    let person_ids = of(NotificationSubject::Person);

    let (tasks, notes, kpis, people) = task::try_join!(
        async {
            if task_ids.is_empty() {
                Ok(Vec::new())
            } else {
                Task::query().filter(Task::id.is_in(&task_ids)).get().await
            }
        },
        async {
            if note_ids.is_empty() {
                Ok(Vec::new())
            } else {
                Note::query().filter(Note::id.is_in(&note_ids)).get().await
            }
        },
        async {
            if kpi_ids.is_empty() {
                Ok(Vec::new())
            } else {
                Kpi::query().filter(Kpi::id.is_in(&kpi_ids)).get().await
            }
        },
        async {
            if person_ids.is_empty() {
                Ok(Vec::new())
            } else {
                Person::query().filter(Person::id.is_in(&person_ids)).get().await
            }
        },
    )?;

    let mut titles: HashMap<Uuid, String> = HashMap::new();
    titles.extend(tasks.into_iter().map(|task| (task.id, task.title)));
    titles.extend(notes.into_iter().map(|note| (note.id, note.title)));
    titles.extend(kpis.into_iter().map(|kpi| (kpi.id, kpi.name)));
    titles.extend(people.into_iter().map(|person| (person.id, person.name().to_owned())));

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            Some(Notice {
                title: titles.get(&row.subject_id)?.clone(),
                actor: row
                    .actor
                    .try_loaded()
                    .and_then(Option::as_ref)
                    .map(|user| user.name.clone()),
                id: row.id,
                kind: row.kind,
                created_at: row.created_at,
                read: row.read_at.is_some(),
            })
        })
        .collect())
}
