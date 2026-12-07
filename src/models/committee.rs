use laravel::auth::policy;
use laravel::db::Condition;
use laravel::model::{Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};

use crate::models::{Note, Task, TaskStatus, User};
use crate::support::committees::search_text;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CommitteeScope {
    #[default]
    Internal,
    External,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CommitteeStatus {
    #[default]
    Active,
    Archived,
}

#[model]
pub struct Committee {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub name: String,
    pub description: Option<String>,
    pub ownership: Option<String>,
    #[default]
    pub scope: CommitteeScope,
    #[default]
    pub status: CommitteeStatus,
    #[default]
    pub sort_order: i64,
    #[default]
    #[serde(skip)]
    pub search_text: String,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub deleted_op_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    // COMM-B02: the four figures a card carries, each over the committee's live top-level tasks.
    #[has_many(filter = Task::deleted_at.is_null() & Task::parent_id.is_null() & Task::status.ne(TaskStatus::Completed))]
    pub open_tasks: HasMany<Task>,
    #[has_many(filter = Task::deleted_at.is_null() & Task::parent_id.is_null() & Task::status.eq(TaskStatus::Completed))]
    pub completed_tasks: HasMany<Task>,
    // The open tasks twice more, so one query can count the late ones and today's beside them...
    #[has_many(filter = Task::deleted_at.is_null() & Task::parent_id.is_null() & Task::status.ne(TaskStatus::Completed))]
    pub overdue_tasks: HasMany<Task>,
    #[has_many(filter = Task::deleted_at.is_null() & Task::parent_id.is_null() & Task::status.ne(TaskStatus::Completed))]
    pub today_tasks: HasMany<Task>,
    #[has_many(filter = Note::deleted_at.is_null())]
    pub notes: HasMany<Note>,
}

impl Committee {
    pub fn live() -> Condition {
        Committee::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        Committee::deleted_at.is_not_null()
    }

    /// Which committees new work can be given to (COMM-B03).
    pub fn active() -> Condition {
        Committee::live() & Committee::status.eq(CommitteeStatus::Active)
    }
}

pub struct CommitteePolicy;

#[policy]
impl CommitteePolicy {
    fn before(user: &User) -> Option<bool> {
        user.sees_all().then_some(true)
    }

    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(_user: &User, _committee: &Committee) -> bool {
        true
    }

    pub fn create(_user: &User) -> bool {
        false
    }

    pub fn update(_user: &User, _committee: &Committee) -> bool {
        false
    }

    pub fn update_any(_user: &User) -> bool {
        false
    }

    pub fn delete(_user: &User, _committee: &Committee) -> bool {
        false
    }

    pub fn restore(_user: &User, _committee: &Committee) -> bool {
        false
    }
}

#[factory(Committee)]
pub struct CommitteeFactory;

impl CommitteeFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Committee> {
        let name = fake.sentence();

        create!(Committee {
            search_text: search_text(&name, None, None),
            name: name,
        })
    }

    pub fn named(self, name: &'static str) -> Self {
        self.state(move |committee, _| committee.name(name).search_text(search_text(name, None, None)))
    }

    pub fn external(self) -> Self {
        self.state(|committee, _| committee.scope(CommitteeScope::External))
    }

    pub fn archived(self) -> Self {
        self.state(|committee, _| committee.status(CommitteeStatus::Archived))
    }

    pub fn at(self, position: i64) -> Self {
        self.state(move |committee, _| committee.sort_order(position))
    }

    pub fn trashed(self) -> Self {
        self.state(|committee, _| {
            committee
                .deleted_at(laravel::now().minus(1.minutes()))
                .deleted_op_id(laravel::str::uuid7())
        })
    }
}
