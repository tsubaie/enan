use std::sync::atomic::{AtomicI64, Ordering};

use laravel::auth::{Access, policy};
use laravel::db::Condition;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::{Committee, Note, Person, User, ViewerScope};
use crate::support::tasks::search_text;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    #[default]
    Inbox,
    NextAction,
    WaitingOn,
    Someday,
    Completed,
    Closed,
}

impl TaskStatus {
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::Closed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    Medium,
    High,
    Urgent,
}

#[model]
pub struct Task {
    pub id: Uuid,
    #[default]
    pub revision: i64,
    pub title: String,
    pub description: Option<String>,
    #[default]
    pub status: TaskStatus,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<Date>,
    pub snoozed_until: Option<Date>,
    pub snoozed_by: Option<Uuid>,
    pub completed_at: Option<Timestamp>,
    pub closed_at: Option<Timestamp>,
    pub parent_id: Option<Uuid>,
    pub owner_id: Option<Uuid>,
    /// COMM-I03: kept when the committee is archived or in the trash.
    pub committee_id: Option<Uuid>,
    /// NOTES-I05: the one note this task came out of, if any.
    pub source_note_id: Option<Uuid>,
    /// Optional committee decision this task implements.
    pub decision_id: Option<Uuid>,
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

    #[belongs_to(foreign_key = "owner_id")]
    pub owner: BelongsTo<Option<Person>>,
    #[belongs_to]
    pub committee: BelongsTo<Option<Committee>>,
    // NOTES-I06: a note in the trash is still the note the task came from.
    #[belongs_to(foreign_key = "source_note_id")]
    pub source_note: BelongsTo<Option<Note>>,
    #[has_many(foreign_key = "parent_id", filter = Task::deleted_at.is_null())]
    pub subtasks: HasMany<Task>,
    #[has_many(
        foreign_key = "parent_id",
        filter = Task::deleted_at.is_null() & Task::status.eq(TaskStatus::Completed)
    )]
    pub done_subtasks: HasMany<Task>,
}

// The framework's soft deletes add the column only, so every query goes through these scopes...
impl Task {
    /// ACCESS-B02: a task's definition is changed by whoever created it, or by the full workspace.
    pub fn editable_by(&self, user: &User) -> bool {
        user.sees_all() || self.created_by == Some(user.id)
    }

    /// ACCESS-I06: the tasks `editable_by` the user, as a query condition for bulk writes.
    pub fn editable_to(user: &User) -> Option<Condition> {
        (!user.sees_all()).then(|| Task::created_by.eq(user.id))
    }

    pub fn live() -> Condition {
        Task::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        Task::deleted_at.is_not_null()
    }

    pub fn top_level() -> Condition {
        Task::parent_id.is_null()
    }

    pub fn open() -> Condition {
        Task::live() & Task::status.ne(TaskStatus::Completed) & Task::status.ne(TaskStatus::Closed)
    }

    /// Tasks the viewer created or directly owns (excludes `subtask_only` parents so parent metadata never leaks).
    pub fn directly_visible_to(viewer: Option<ViewerScope>) -> Option<Condition> {
        let viewer = viewer?;
        let own = Task::created_by.eq(viewer.user_id);

        Some(match viewer.person_id {
            Some(person_id) => own | Task::owner_id.eq(person_id),
            None => own,
        })
    }

    /// Filter for tasks visible in the `All` view, including parent tasks holding a live subtask assigned to `viewer`.
    pub fn visible_to(viewer: Option<ViewerScope>) -> Option<Condition> {
        let direct = Self::directly_visible_to(viewer)?;
        let Some(person_id) = viewer.and_then(|v| v.person_id) else {
            return Some(direct);
        };

        // Match TASKS-B05: include parent tasks that hold a live subtask assigned to this person.
        let holding = Task::query()
            .select_column(Task::parent_id)
            .filter(Task::owner_id.eq(person_id) & Task::live());

        Some(direct | Task::id.is_in(holding))
    }
    /// True when a scoped viewer only sees this parent task because they own a subtask inside it.
    pub fn is_subtask_only_for(&self, viewer: Option<ViewerScope>) -> bool {
        let Some(viewer) = viewer else {
            return false;
        };

        self.created_by != Some(viewer.user_id) && (viewer.person_id.is_none() || self.owner_id != viewer.person_id)
    }

    pub fn snoozed(today: Date) -> Condition {
        Task::open() & Task::snoozed_until.gt(today)
    }

    pub fn active(today: Date) -> Condition {
        Task::open() & (Task::snoozed_until.is_null() | Task::snoozed_until.le(today))
    }
}

pub struct TaskPolicy;

#[policy]
impl TaskPolicy {
    fn before(user: &User, ability: &str) -> Option<bool> {
        if ability == "comment" {
            return None;
        }

        user.sees_all().then_some(true)
    }

    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub async fn view(user: &User, task: &Task) -> laravel::Result<Access> {
        if Self::is_visible(user, task).await? {
            Ok(Access::allow())
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub fn create(_user: &User) -> bool {
        true
    }

    /// Completing, reopening, and working on subtasks of a task the member created or directly owns.
    /// A member who only owns a child subtask can work on that subtask, not on the parent task itself.
    pub async fn work(user: &User, task: &Task) -> laravel::Result<Access> {
        if Self::is_directly_accessible(user, task).await? {
            Ok(Access::allow())
        } else if Self::is_visible(user, task).await? {
            Ok(Access::deny("You only have access to your assigned subtasks."))
        } else {
            Ok(Access::deny_as_not_found())
        }
    }

    pub async fn update(user: &User, task: &Task) -> laravel::Result<Access> {
        Self::creator_only(user, task).await
    }

    pub async fn delete(user: &User, task: &Task) -> laravel::Result<Access> {
        Self::creator_only(user, task).await
    }

    pub fn delete_any(_user: &User) -> bool {
        true
    }

    pub async fn restore(user: &User, task: &Task) -> laravel::Result<Access> {
        Self::creator_only(user, task).await
    }

    pub async fn comment(user: &User, task: &Task) -> laravel::Result<Access> {
        let direct = Self::is_directly_accessible(user, task).await?;
        if !direct && !Self::is_visible(user, task).await? {
            return Ok(Access::deny_as_not_found());
        }
        if task.deleted_at.is_some() {
            return Ok(Access::deny("Trashed tasks cannot be commented on."));
        }
        if direct {
            Ok(Access::allow())
        } else {
            Ok(Access::deny("You only have access to your assigned subtasks."))
        }
    }
}

impl TaskPolicy {
    async fn is_directly_accessible(user: &User, task: &Task) -> laravel::Result<bool> {
        if user.sees_all() || task.created_by == Some(user.id) {
            return Ok(true);
        }

        let person_id = user.linked_person_id().await?;
        if person_id.is_some() && task.owner_id == person_id {
            return Ok(true);
        }

        if let Some(parent_id) = task.parent_id
            && let Some(parent) = Task::find(parent_id).await?
        {
            return Ok(parent.created_by == Some(user.id) || (person_id.is_some() && parent.owner_id == person_id));
        }

        Ok(false)
    }

    async fn is_visible(user: &User, task: &Task) -> laravel::Result<bool> {
        if Self::is_directly_accessible(user, task).await? {
            return Ok(true);
        }

        if let Some(person_id) = user.linked_person_id().await? {
            return Task::query()
                .filter(Task::parent_id.eq(task.id) & Task::live() & Task::owner_id.eq(person_id))
                .exists()
                .await;
        }

        Ok(false)
    }

    async fn creator_only(user: &User, task: &Task) -> laravel::Result<Access> {
        if task.editable_by(user) {
            return Ok(Access::allow());
        }
        if Self::is_visible(user, task).await? {
            Ok(Access::deny("Only the creator can modify this task."))
        } else {
            Ok(Access::deny_as_not_found())
        }
    }
}

#[factory(Task)]
pub struct TaskFactory;

impl TaskFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Task> {
        let title = fake.sentence();

        create!(Task {
            search_text: search_text(&title, None),
            title: title,
        })
    }

    pub fn titled(self, title: &'static str) -> Self {
        self.state(move |task, _| task.title(title).search_text(search_text(title, None)))
    }

    pub fn status(self, status: TaskStatus) -> Self {
        self.state(move |task, _| task.status(status))
    }

    pub fn priority(self, priority: TaskPriority) -> Self {
        self.state(move |task, _| task.priority(priority))
    }

    pub fn due(self, date: Date) -> Self {
        self.state(move |task, _| task.due_date(date))
    }

    pub fn owned_by(self, owner: &Person) -> Self {
        let owner = owner.id;

        self.state(move |task, _| task.owner_id(owner))
    }

    pub fn of_committee(self, committee: &Committee) -> Self {
        let committee = committee.id;

        self.state(move |task, _| task.committee_id(committee))
    }

    pub fn from_note(self, note: &Note) -> Self {
        let note = note.id;

        self.state(move |task, _| task.source_note_id(note))
    }

    pub fn completed(self) -> Self {
        self.state(|task, _| task.status(TaskStatus::Completed).completed_at(laravel::now()))
    }

    pub fn subtask_of(self, parent: &Task) -> Self {
        // A factory's `sequence` restarts with each `create`, so positions come from one counter...
        static NEXT: AtomicI64 = AtomicI64::new(0);
        let parent = parent.id;

        self.state(move |task, _| task.parent_id(parent).sort_order(NEXT.fetch_add(1, Ordering::Relaxed)))
    }

    pub fn trashed(self) -> Self {
        self.state(|task, _| {
            task.deleted_at(laravel::now().minus(1.minutes()))
                .deleted_op_id(laravel::str::uuid7())
        })
    }
}
