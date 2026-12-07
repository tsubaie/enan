use laravel::auth::{Access, policy};
use laravel::db::{Condition, Json};
use laravel::model::{BelongsTo, BelongsToMany, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::models::{Committee, Person, Task, TaskStatus, User, ViewerScope};
use crate::support::notes::search_text;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum NoteType {
    BoardMeeting,
    ExecutiveMeeting,
    SectorMeeting,
    OneOnOne,
    Personal,
    Other,
}

#[model]
pub struct Note {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub title: String,
    /// Markdown, as it was written.
    pub content: Option<String>,
    pub note_type: Option<NoteType>,
    pub note_date: Date,
    #[default]
    pub tags: Json<Vec<String>>,
    pub archived_at: Option<Timestamp>,
    /// COMM-I03: kept when the committee is archived or in the trash.
    pub committee_id: Option<Uuid>,
    #[default]
    #[serde(skip)]
    pub search_text: String,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub deleted_op_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[belongs_to]
    pub committee: BelongsTo<Option<Committee>>,
    // NOTES-B08: everyone the content mentions, in the trash or not. A save replaces this set.
    #[belongs_to_many]
    pub people: BelongsToMany<Person>,
    /// NOTES-I04: the mentioned people a reader is shown, which leaves out the ones in the trash.
    #[belongs_to_many(filter = Person::deleted_at.is_null())]
    pub participants: BelongsToMany<Person>,
    /// NOTES-B09: the live tasks that came out of this note.
    #[has_many(foreign_key = "source_note_id", filter = Task::deleted_at.is_null())]
    pub tasks: HasMany<Task>,
    #[has_many(
        foreign_key = "source_note_id",
        filter = Task::deleted_at.is_null() & Task::status.ne(TaskStatus::Completed)
    )]
    pub open_tasks: HasMany<Task>,
}

impl Note {
    /// ACCESS-B06: a note's metadata is changed by whoever created it, or by the full workspace.
    pub fn editable_by(&self, user: &User) -> bool {
        user.sees_all() || self.created_by == Some(user.id)
    }

    /// ACCESS-I06: the notes `editable_by` the user, as a query condition for bulk writes.
    pub fn editable_to(user: &User) -> Option<Condition> {
        (!user.sees_all()).then(|| Note::created_by.eq(user.id))
    }

    pub fn live() -> Condition {
        Note::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        Note::deleted_at.is_not_null()
    }

    /// NOTES-I07: archived says nothing about the trash.
    pub fn archived() -> Condition {
        Note::archived_at.is_not_null()
    }

    /// Filter for notes visible to `viewer`. `None` means the user sees all notes.
    pub fn visible_to(viewer: Option<ViewerScope>) -> Option<Condition> {
        let viewer = viewer?;
        let own = Note::created_by.eq(viewer.user_id);

        Some(match viewer.person_id {
            Some(person_id) => own | Note::participants.exists_where(Person::id.eq(person_id)),
            None => own,
        })
    }
}

pub struct NotePolicy;

#[policy]
impl NotePolicy {
    fn before(user: &User) -> Option<bool> {
        user.sees_all().then_some(true)
    }

    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub async fn view(user: &User, note: &Note) -> laravel::Result<Access> {
        if Self::is_visible(user, note).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub fn create(_user: &User) -> bool {
        true
    }

    pub async fn update(user: &User, note: &Note) -> laravel::Result<Access> {
        Self::creator_only(user, note).await
    }

    pub async fn update_content(user: &User, note: &Note) -> laravel::Result<Access> {
        if Self::is_visible(user, note).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub fn update_any(_user: &User) -> bool {
        true
    }

    pub async fn delete(user: &User, note: &Note) -> laravel::Result<Access> {
        Self::creator_only(user, note).await
    }

    pub fn delete_any(_user: &User) -> bool {
        true
    }

    pub async fn restore(user: &User, note: &Note) -> laravel::Result<Access> {
        Self::creator_only(user, note).await
    }
}

impl NotePolicy {
    async fn is_visible(user: &User, note: &Note) -> laravel::Result<bool> {
        if user.sees_all() || note.created_by == Some(user.id) {
            return Ok(true);
        }

        let Some(person_id) = user.linked_person_id().await? else {
            return Ok(false);
        };

        Note::query()
            .filter(Note::id.eq(note.id) & Note::participants.exists_where(Person::id.eq(person_id)))
            .exists()
            .await
    }

    async fn creator_only(user: &User, note: &Note) -> laravel::Result<Access> {
        if note.editable_by(user) {
            return Ok(Access::allow());
        }
        if Self::is_visible(user, note).await? {
            Ok(Access::deny("Only the creator can delete this note."))
        } else {
            Ok(Access::deny_as_not_found())
        }
    }
}

#[factory(Note)]
pub struct NoteFactory;

impl NoteFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Note> {
        let title = fake.sentence();

        create!(Note {
            search_text: search_text(&title, None, &[]),
            title: title,
            note_date: laravel::time::today(),
        })
    }

    pub fn titled(self, title: &'static str) -> Self {
        self.state(move |note, _| note.title(title).search_text(search_text(title, None, &[])))
    }

    pub fn written(self, content: &'static str) -> Self {
        self.state(move |note, _| note.content(content))
    }

    pub fn dated(self, date: Date) -> Self {
        self.state(move |note, _| note.note_date(date))
    }

    pub fn typed(self, note_type: NoteType) -> Self {
        self.state(move |note, _| note.note_type(note_type))
    }

    pub fn tagged(self, tags: &'static [&'static str]) -> Self {
        self.state(move |note, _| note.tags(Json(tags.iter().map(|tag| (*tag).to_owned()).collect())))
    }

    pub fn of_committee(self, committee: &Committee) -> Self {
        let committee = committee.id;

        self.state(move |note, _| note.committee_id(committee))
    }

    pub fn archived(self) -> Self {
        self.state(|note, _| note.archived_at(laravel::now().minus(1.minutes())))
    }

    pub fn trashed(self) -> Self {
        self.state(|note, _| {
            note.deleted_at(laravel::now().minus(1.minutes()))
                .deleted_op_id(laravel::str::uuid7())
        })
    }
}
