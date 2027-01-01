use std::collections::HashMap;

use laravel::db::{self, Builder};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::{Timestamp, ToSpan};
use laravel::{notification, task};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::actions::{ai_settings as ai_settings_actions, mail_settings, settings};
use crate::http::handlers::{ai_settings, kpis, notes, people, tasks, voice_inbox};
use crate::models::{
    AiSettings, Kpi, Note, Notification, NotificationKind, NotificationSubject, Person, Task, User, ViewerScope,
    VoiceCapture, VoiceCaptureStatus,
};
use crate::notifications::Notified;
use crate::support::json_schema::Moment;
use crate::support::locale::Locale;

/// NOTIF-B09: the page reads this many lines and shows them a screen at a time.
const FEED: u64 = 100;
/// NOTIF-B07: the bell shows this many, unread first.
const PREVIEW: u64 = 10;
/// NOTIF-B13: how long a line is kept, by whether it was read.
const READ_DAYS: i64 = 30;
const UNREAD_DAYS: i64 = 180;

/// NOTIF-B10: the kinds the page's filter offers together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "NotificationGroup")]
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
            Self::All => NotificationKind::VARIANTS,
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

#[derive(Debug, Serialize, JsonSchema)]
pub struct Notice {
    pub id: Uuid,
    pub kind: NotificationKind,
    /// The record's name as it is now, not as it was when the line was written.
    pub title: String,
    /// What the line is about, and its ID. A month of AI spending has no record, so its ID opens nothing.
    pub subject_type: NotificationSubject,
    pub subject_id: Uuid,
    pub actor: Option<String>,
    #[schemars(with = "Moment")]
    pub created_at: Timestamp,
    pub read: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "NotificationFeed")]
pub struct Feed {
    pub items: Vec<Notice>,
    /// Every unread line, whatever the filter: the bell's number.
    pub unread: u64,
    /// The lines the filter matches, up to as many as the page reads.
    pub total: u64,
}

/// NOTIF-B30: where one kind of notification goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Channels {
    pub in_app: bool,
    pub email: bool,
}

impl Default for Channels {
    fn default() -> Self {
        Self {
            in_app: true,
            email: false,
        }
    }
}

/// NOTIF-B30: the workspace's choice for each kind, every kind named.
pub async fn channels() -> laravel::Result<Vec<(NotificationKind, Channels)>> {
    let saved = settings::get("notifications.channels").await?;

    Ok(NotificationKind::VARIANTS
        .iter()
        .copied()
        .map(|kind| {
            let chosen = serde_json::to_value(kind)
                .ok()
                .and_then(|name| saved.get(name.as_str()?).cloned())
                .and_then(|channels| serde_json::from_value(channels).ok())
                .unwrap_or_default();

            (kind, chosen)
        })
        .collect())
}

/// NOTIF-B01..B03: a line for each of these people who is a member, except whoever caused it. A line
/// still unread is brought to the top again rather than written twice, so this is safe to run twice.
pub async fn emit(
    actor: Option<Uuid>,
    kind: NotificationKind,
    subject: (NotificationSubject, Uuid),
    people: &[Uuid],
) -> laravel::Result<()> {
    let linked: Vec<Option<Uuid>> = Person::query()
        .filter(Person::live() & Person::id.is_in(people) & Person::user_id.is_not_null())
        .pluck(Person::user_id)
        .await?;
    let linked: Vec<_> = linked.into_iter().flatten().collect();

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
    let chosen = channels_of(kind).await?;
    let mut emailed = Vec::new();

    for user in active_users(users, actor).await? {
        if chosen.in_app {
            let refreshed = Notification::query()
                .filter(
                    Notification::user_id.eq(user.id)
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
        }

        // NOTIF-B32: a kind kept out of the app is still written, as read, so a reminder knows it was sent.
        let read_at = (!chosen.in_app).then(laravel::now);
        let written = create!(Notification {
            user_id: user.id,
            kind: kind,
            subject_type: subject_type,
            subject_id: subject_id,
            actor_id: actor,
            read_at: read_at,
        })
        .await;

        match written {
            Ok(_) if chosen.email => emailed.push(user),
            Ok(_) => {}
            // Two changes at once: the other one wrote the line.
            Err(error) if db::is_unique_violation(&error) => {}
            Err(error) => return Err(error),
        }
    }

    email(actor, kind, subject, &emailed).await
}

/// NOTIF-B33: each member a new line was written for hears it by email too, in their own language.
async fn email(
    actor: Option<Uuid>,
    kind: NotificationKind,
    (subject_type, subject_id): (NotificationSubject, Uuid),
    users: &[User],
) -> laravel::Result<()> {
    // Without mail, every email would fail on the queue and wait there as a failed job.
    if users.is_empty() || !mail_settings::can_send().await? {
        return Ok(());
    }
    let Some(title) = title_of(subject_type, subject_id).await? else {
        return Ok(());
    };
    let actor = match actor {
        Some(id) => User::find(id).await?.map(|user| user.name),
        None => None,
    };
    let workspace = settings::text("workspace.name").await?;
    let fallback = settings::text("workspace.default_locale").await?;
    let url = record_url(subject_type, subject_id)?;

    let ai_enabled = ai_settings_actions::enabled().await?;

    for user in users {
        if let Some(viewer) = user.viewer_scope().await?
            && !shown(user.id, Some(viewer), ai_enabled)
                .filter(Notification::subject_type.eq(subject_type) & Notification::subject_id.eq(subject_id))
                .exists()
                .await?
        {
            continue;
        }

        let locale = settings::preferences(user)
            .await?
            .into_iter()
            .find(|(key, _)| key == "user.locale")
            .and_then(|(_, code)| Locale::parse(code.as_str()?))
            .or_else(|| Locale::parse(&fallback))
            .unwrap_or_default();

        notification::to(user)
            .queue(Notified {
                kind,
                subject: subject_type,
                title: title.clone(),
                actor: actor.clone(),
                url: url.clone(),
                workspace: workspace.clone(),
                locale,
            })
            .await?;
    }

    Ok(())
}

/// `2026-12` as the id its notifications are about.
fn budget_subject(month: &str) -> Uuid {
    Uuid::from_u128(month.replace('-', "").parse().unwrap_or_default())
}

fn budget_month(subject: Uuid) -> String {
    let digits = subject.as_u128();

    format!("{:04}-{:02}", digits / 100, digits % 100)
}

/// AI-B13: each administrator hears each thing about a month's budget once.
pub async fn tell_admins_of_budget(kind: NotificationKind, month: &str) -> laravel::Result<()> {
    let subject = budget_subject(month);
    let told: Vec<Uuid> = Notification::query()
        .filter(Notification::kind.eq(kind) & Notification::subject_id.eq(subject))
        .pluck(Notification::user_id)
        .await?;
    let admins: Vec<Uuid> = User::query().filter(User::active_admins()).pluck(User::id).await?;
    let untold: Vec<Uuid> = admins.into_iter().filter(|id| !told.contains(id)).collect();

    emit_to_users(None, kind, (NotificationSubject::AiBudget, subject), &untold).await
}

/// NOTIF-B05: where a line about this record opens it.
pub fn record_url(subject_type: NotificationSubject, subject_id: Uuid) -> laravel::Result<String> {
    let panel = subject_id.to_string();

    match subject_type {
        // The tasks list opens on a view that may not hold the task; All holds every open one.
        NotificationSubject::Task => route!(tasks::index, view = "all", panel = panel.as_str()),
        NotificationSubject::Note => route!(notes::index, panel = panel.as_str()),
        NotificationSubject::Kpi => route!(kpis::index, panel = panel.as_str()),
        NotificationSubject::Person => route!(people::index, panel = panel.as_str()),
        NotificationSubject::AiSlot | NotificationSubject::AiBudget => route!(ai_settings::show),
        NotificationSubject::VoiceCapture => route!(voice_inbox::index, capture = panel.as_str()),
    }
}

async fn channels_of(kind: NotificationKind) -> laravel::Result<Channels> {
    Ok(channels()
        .await?
        .into_iter()
        .find_map(|(one, chosen)| (one == kind).then_some(chosen))
        .unwrap_or_default())
}

/// NOTIF-B32: the kinds the workspace shows in the app.
async fn in_app_kinds() -> laravel::Result<Vec<NotificationKind>> {
    Ok(channels()
        .await?
        .into_iter()
        .filter_map(|(kind, chosen)| chosen.in_app.then_some(kind))
        .collect())
}

/// The record's name as it is now, or `None` when it is gone or in the trash.
async fn title_of(subject_type: NotificationSubject, id: Uuid) -> laravel::Result<Option<String>> {
    Ok(match subject_type {
        NotificationSubject::Task => Task::query()
            .filter(Task::id.eq(id) & Task::deleted_at.is_null())
            .first()
            .await?
            .map(|task| task.title),
        NotificationSubject::Note => Note::query()
            .filter(Note::id.eq(id) & Note::deleted_at.is_null())
            .first()
            .await?
            .map(|note| note.title),
        NotificationSubject::Kpi => Kpi::query()
            .filter(Kpi::id.eq(id) & Kpi::deleted_at.is_null())
            .first()
            .await?
            .map(|kpi| kpi.name),
        NotificationSubject::Person => Person::query()
            .filter(Person::live() & Person::id.eq(id))
            .first()
            .await?
            .map(|person| person.name().to_owned()),
        // Only the column: a key sealed with an old `APP_KEY` must not break the bell.
        NotificationSubject::AiSlot => {
            let models: Vec<String> = AiSettings::query()
                .filter(AiSettings::id.eq(id))
                .pluck(AiSettings::model)
                .await?;
            models.into_iter().next()
        }
        NotificationSubject::AiBudget => Some(budget_month(id)),
        // VOICE-B06: never put private transcript text into notification titles.
        NotificationSubject::VoiceCapture => {
            let now: Timestamp = laravel::now().into();
            VoiceCapture::query()
                .filter(
                    VoiceCapture::id.eq(id)
                        & VoiceCapture::status.ne(VoiceCaptureStatus::Expired)
                        & (VoiceCapture::transcript_expires_at.is_null() | VoiceCapture::transcript_expires_at.gt(now)),
                )
                .exists()
                .await?
                .then(|| "Voice".to_owned())
        }
    })
}

pub async fn feed(user: &User, query: FeedQuery) -> laravel::Result<Feed> {
    let kinds: Vec<NotificationKind> = in_app_kinds()
        .await?
        .into_iter()
        .filter(|kind| query.group.kinds().contains(kind))
        .collect();
    let viewer = user.viewer_scope().await?;
    let ai_enabled = ai_settings_actions::enabled().await?;
    let rows = shown(user.id, viewer, ai_enabled)
        .filter(Notification::kind.is_in(&kinds))
        .filter(query.unread.then(|| Notification::read_at.is_null()))
        .order_by(Notification::created_at.desc())
        .order_by(Notification::id.desc())
        .limit(FEED)
        .with(Notification::actor)
        .get()
        .await?;

    Ok(Feed {
        total: rows.len() as u64,
        items: notices(rows).await?,
        unread: unread_count(user.id, viewer).await?,
    })
}

pub async fn preview(user: &User) -> laravel::Result<Vec<Notice>> {
    let ai_enabled = ai_settings_actions::enabled().await?;
    let rows = shown(user.id, user.viewer_scope().await?, ai_enabled)
        .filter(Notification::kind.is_in(&in_app_kinds().await?))
        .order_by(db::raw!("read_at is not null"))
        .order_by(Notification::created_at.desc())
        .order_by(Notification::id.desc())
        .limit(PREVIEW)
        .with(Notification::actor)
        .get()
        .await?;

    notices(rows).await
}

pub async fn unread_count(user: Uuid, viewer: Option<ViewerScope>) -> laravel::Result<u64> {
    let ai_enabled = ai_settings_actions::enabled().await?;
    shown(user, viewer, ai_enabled)
        .filter(Notification::kind.is_in(&in_app_kinds().await?))
        .filter(Notification::read_at.is_null())
        .count()
        .await
}

pub async fn mark_read(user: &User, notification: &Notification) -> laravel::Result<()> {
    let ai_enabled = ai_settings_actions::enabled().await?;
    shown(user.id, user.viewer_scope().await?, ai_enabled)
        .filter(Notification::kind.is_in(&in_app_kinds().await?))
        .filter(Notification::id.eq(notification.id))
        .first_or_fail()
        .await?;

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
async fn active_users(users: &[Uuid], actor: Option<Uuid>) -> laravel::Result<Vec<User>> {
    User::query()
        .filter(User::id.is_in(users) & User::is_active.eq(true))
        .filter(actor.map(|id| User::id.ne(id)))
        .get()
        .await
}

/// NOTIF-B06: a line about a record in the trash is neither shown nor counted; it returns with the record.
fn shown(user: Uuid, viewer: Option<ViewerScope>, ai_enabled: bool) -> Builder<Notification> {
    let now: Timestamp = laravel::now().into();
    let related = |table, id| db::table(table).filter(db::col(id).eq(db::col("notifications.subject_id")));
    let tasks = related("tasks", "tasks.id")
        .filter(Task::live())
        .filter(Task::directly_visible_to(viewer));
    let notes = related("notes", "notes.id")
        .filter(Note::live())
        .filter(Note::visible_to(viewer));
    let kpis = related("kpis", "kpis.id")
        .filter(Kpi::live())
        .filter(Kpi::visible_to(viewer));
    let people = related("people", "people.id").filter(Person::live());
    let ai_slots = related("ai_settings", "ai_settings.id");
    let voice_captures = related("voice_captures", "voice_captures.id").filter(
        VoiceCapture::owner_id.eq(user)
            & VoiceCapture::status.ne(VoiceCaptureStatus::Expired)
            & (VoiceCapture::transcript_expires_at.is_null() | VoiceCapture::transcript_expires_at.gt(now)),
    );
    let subject = |kind| Notification::subject_type.eq(kind);

    let visible = (subject(NotificationSubject::Task) & db::exists(tasks))
        | (subject(NotificationSubject::Note) & db::exists(notes))
        | (subject(NotificationSubject::Kpi) & db::exists(kpis))
        | (subject(NotificationSubject::Person) & db::exists(people))
        | (subject(NotificationSubject::AiSlot) & db::exists(ai_slots))
        | subject(NotificationSubject::AiBudget);

    let visible = if ai_enabled {
        visible | (subject(NotificationSubject::VoiceCapture) & db::exists(voice_captures))
    } else {
        visible
    };

    Notification::query()
        .filter(Notification::user_id.eq(user))
        .filter(visible)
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
    for id in of(NotificationSubject::AiSlot) {
        if let Some(model) = title_of(NotificationSubject::AiSlot, id).await? {
            titles.insert(id, model);
        }
    }

    titles.extend(
        of(NotificationSubject::AiBudget)
            .into_iter()
            .map(|id| (id, budget_month(id))),
    );
    // VOICE-B06: generic label — private transcript content never appears in notifications.
    titles.extend(
        of(NotificationSubject::VoiceCapture)
            .into_iter()
            .map(|id| (id, String::new())),
    );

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
                subject_type: row.subject_type,
                subject_id: row.subject_id,
                created_at: row.created_at,
                read: row.read_at.is_some(),
            })
        })
        .collect())
}
