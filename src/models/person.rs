use laravel::auth::policy;
use laravel::db::{Condition, Json};
use laravel::model::{BelongsToMany, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::{Timestamp, ToSpan};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::{Note, Task, TaskStatus, User};
use crate::support::people::search_text;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PersonKind {
    Internal,
    #[default]
    External,
}

#[model(table = "people")]
pub struct Person {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub full_name: String,
    pub display_name: Option<String>,
    pub honorific: Option<String>,
    pub organization: Option<String>,
    pub role_title: Option<String>,
    #[default]
    pub kind: PersonKind,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub notes: Option<String>,
    #[default]
    pub tags: Json<Vec<String>>,
    #[default]
    pub is_assignable: bool,
    /// The hue of the person's mark, when someone chose one; otherwise it comes from their name.
    pub color_hue: Option<i64>,
    /// The letters of the person's mark, when someone typed them; otherwise they come from the name.
    pub initials: Option<String>,
    #[default]
    #[serde(skip)]
    pub search_text: String,
    /// ADMIN-B06: the member this person is, when they have an account; one person a member.
    pub user_id: Option<Uuid>,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub deleted_op_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    // Tasks and subtasks alike: a line of someone's checklist given to this person is work of theirs.
    #[has_many(
        foreign_key = "owner_id",
        filter = Task::deleted_at.is_null() & Task::status.ne(TaskStatus::Completed) & Task::status.ne(TaskStatus::Closed)
    )]
    pub open_tasks: HasMany<Task>,
    // The same tasks again, so the list can count the late ones beside the open ones in one query...
    #[has_many(
        foreign_key = "owner_id",
        filter = Task::deleted_at.is_null() & Task::status.ne(TaskStatus::Completed) & Task::status.ne(TaskStatus::Closed)
    )]
    pub late_tasks: HasMany<Task>,
    /// NOTES-B15: the notes whose content mentions this person, as the notes list shows them: not in
    /// the trash and not archived.
    #[belongs_to_many(filter = Note::deleted_at.is_null() & Note::archived_at.is_null())]
    pub mentioned_in: BelongsToMany<Note>,
}

impl Person {
    pub fn live() -> Condition {
        Person::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        Person::deleted_at.is_not_null()
    }

    /// Who may be given a task (PEOPLE-I03).
    pub fn assignable() -> Condition {
        Person::live() & Person::is_assignable.eq(true)
    }

    /// The name other records show for this person.
    pub fn name(&self) -> &str {
        self.display_name.as_deref().unwrap_or(&self.full_name)
    }
}

pub struct PersonPolicy;

#[policy]
impl PersonPolicy {
    fn before(user: &User, ability: &str) -> Option<bool> {
        if ability == "comment" {
            return None;
        }

        user.sees_all().then_some(true)
    }

    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(_user: &User, _person: &Person) -> bool {
        true
    }

    pub fn create(_user: &User) -> bool {
        false
    }

    pub fn update(_user: &User, _person: &Person) -> bool {
        false
    }

    pub fn delete(_user: &User, _person: &Person) -> bool {
        false
    }

    pub fn delete_any(_user: &User) -> bool {
        false
    }

    pub fn restore(_user: &User, _person: &Person) -> bool {
        false
    }

    pub fn comment(_user: &User, person: &Person) -> bool {
        person.deleted_at.is_none()
    }
}

#[factory(Person)]
pub struct PersonFactory;

impl PersonFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Person> {
        let name = fake.name();

        create!(Person {
            search_text: search_text(&name, [None; 4]),
            full_name: name,
        })
    }

    pub fn named(self, name: &'static str) -> Self {
        self.state(move |person, _| person.full_name(name).search_text(search_text(name, [None; 4])))
    }

    pub fn internal(self) -> Self {
        self.state(|person, _| person.kind(PersonKind::Internal))
    }

    pub fn assignable(self) -> Self {
        self.state(|person, _| person.is_assignable(true))
    }

    pub fn tagged(self, tags: &'static [&'static str]) -> Self {
        self.state(move |person, _| person.tags(tags.iter().map(|tag| (*tag).to_owned()).collect::<Vec<String>>()))
    }

    pub fn trashed(self) -> Self {
        self.state(|person, _| {
            person
                .deleted_at(laravel::now().minus(1.minutes()))
                .deleted_op_id(laravel::str::uuid7())
        })
    }
}
