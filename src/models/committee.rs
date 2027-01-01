use laravel::auth::{Access, policy};
use laravel::db::Condition;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::{Note, Task, TaskStatus, User, ViewerScope};
use crate::support::committees::search_text;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommitteeScope {
    #[default]
    Internal,
    External,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommitteeStatus {
    #[default]
    Active,
    Archived,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommitteeMemberRole {
    Chair,
    ViceChair,
    Secretary,
    #[default]
    Member,
    Observer,
}

impl CommitteeMemberRole {
    pub fn rank(self) -> u8 {
        match self {
            Self::Chair => 0,
            Self::ViceChair => 1,
            Self::Secretary => 2,
            Self::Member => 3,
            Self::Observer => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DecisionStatus {
    #[default]
    PendingImplementation,
    Implemented,
    Deferred,
    Superseded,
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

    #[has_many(filter = Task::deleted_at.is_null() & Task::parent_id.is_null())]
    pub tasks: HasMany<Task>,
    // COMM-B02: the four figures a card carries, each over the committee's live top-level tasks.
    #[has_many(filter = Task::deleted_at.is_null() & Task::parent_id.is_null() & Task::status.ne(TaskStatus::Completed) & Task::status.ne(TaskStatus::Closed))]
    pub open_tasks: HasMany<Task>,
    #[has_many(filter = Task::deleted_at.is_null() & Task::parent_id.is_null() & Task::status.eq(TaskStatus::Completed))]
    pub completed_tasks: HasMany<Task>,
    // The open tasks twice more, so one query can count the late ones and today's beside them...
    #[has_many(filter = Task::deleted_at.is_null() & Task::parent_id.is_null() & Task::status.ne(TaskStatus::Completed) & Task::status.ne(TaskStatus::Closed))]
    pub overdue_tasks: HasMany<Task>,
    #[has_many(filter = Task::deleted_at.is_null() & Task::parent_id.is_null() & Task::status.ne(TaskStatus::Completed) & Task::status.ne(TaskStatus::Closed))]
    pub today_tasks: HasMany<Task>,
    #[has_many(filter = Note::deleted_at.is_null())]
    pub notes: HasMany<Note>,
    #[has_many(filter = CommitteeMember::deleted_at.is_null())]
    pub members: HasMany<CommitteeMember>,
    #[has_many(filter = CommitteeDecision::deleted_at.is_null())]
    pub decisions: HasMany<CommitteeDecision>,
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

    /// Filter for committees visible to `viewer`. `None` means the user sees all committees.
    pub fn visible_to(viewer: Option<ViewerScope>) -> Option<Condition> {
        let viewer = viewer?;
        let mut visible = Committee::created_by.eq(viewer.user_id);

        if let Some(tasks) = Task::directly_visible_to(Some(viewer)) {
            visible |= Committee::tasks.exists_where(tasks);
        }
        if let Some(notes) = Note::visible_to(Some(viewer)) {
            visible |= Committee::notes.exists_where(notes);
        }

        Some(visible)
    }
}

#[model(table = "committee_members")]
pub struct CommitteeMember {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub committee_id: Uuid,
    pub name: String,
    #[default]
    pub role: CommitteeMemberRole,
    #[default]
    pub sort_order: i64,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub deleted_op_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[belongs_to(foreign_key = "committee_id")]
    pub committee: BelongsTo<Committee>,
}

impl CommitteeMember {
    pub fn live() -> Condition {
        CommitteeMember::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        CommitteeMember::deleted_at.is_not_null()
    }
}

#[model(table = "committee_decisions")]
pub struct CommitteeDecision {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub committee_id: Uuid,
    pub reference_code: String,
    pub title: String,
    pub rationale: Option<String>,
    pub decision_date: Date,
    #[default]
    pub status: DecisionStatus,
    pub source_note_id: Option<Uuid>,
    #[default]
    #[serde(skip)]
    pub search_text: String,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub deleted_op_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,

    #[belongs_to(foreign_key = "committee_id")]
    pub committee: BelongsTo<Committee>,
    #[belongs_to(foreign_key = "source_note_id")]
    pub source_note: BelongsTo<Option<Note>>,
    #[has_many(foreign_key = "decision_id", filter = Task::deleted_at.is_null())]
    pub tasks: HasMany<Task>,
    #[has_many(foreign_key = "decision_id", filter = Task::deleted_at.is_null() & (Task::status.eq(TaskStatus::Completed) | Task::status.eq(TaskStatus::Closed)))]
    pub completed_tasks: HasMany<Task>,
}

impl CommitteeDecision {
    pub fn live() -> Condition {
        CommitteeDecision::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        CommitteeDecision::deleted_at.is_not_null()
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

    pub async fn view(user: &User, committee: &Committee) -> laravel::Result<Access> {
        if Self::is_visible(user, committee).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub fn create(_user: &User) -> bool {
        false
    }

    pub async fn update(user: &User, committee: &Committee) -> laravel::Result<Access> {
        Self::read_only(user, committee).await
    }

    pub fn update_any(_user: &User) -> bool {
        false
    }

    pub async fn delete(user: &User, committee: &Committee) -> laravel::Result<Access> {
        Self::read_only(user, committee).await
    }

    pub async fn restore(user: &User, committee: &Committee) -> laravel::Result<Access> {
        Self::read_only(user, committee).await
    }
}

impl CommitteePolicy {
    /// ACCESS-I01: a hidden committee is not found; a visible one is read-only.
    async fn read_only(user: &User, committee: &Committee) -> laravel::Result<Access> {
        if Self::is_visible(user, committee).await? {
            Ok(Access::deny("Committees are read-only for your access level."))
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    async fn is_visible(user: &User, committee: &Committee) -> laravel::Result<bool> {
        if user.sees_all() || committee.created_by == Some(user.id) {
            return Ok(true);
        }

        let scope = user.viewer_scope().await?;
        let Some(filter) = Committee::visible_to(scope) else {
            return Ok(true);
        };

        Committee::query()
            .filter(Committee::id.eq(committee.id) & filter)
            .exists()
            .await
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
