use async_trait::async_trait;
use laravel::container::singleton;
use laravel::db::{self, Builder, Condition, IntoExpr};
use laravel::model::create;
use laravel::pagination::Paginator;
use laravel::prelude::Dates;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::Sometimes;
use serde::Serialize;

use crate::models::{AuditEntry, Task, TaskPolicy, TaskPriority, TaskStatus, User};
use crate::support::tasks::{Band, TaskSort, TaskView, band_of, normalize, search_text, today};

mod completion;
mod subtasks;

pub use subtasks::{GroupTasks, Grouping, OrderSubtasks, Progress, PromoteTask, Subtask};

/// How many rows one "Show more" adds (EP-B47).
const PAGE: u64 = 20;

/// How far back the Completed view reaches (TASKS-B04).
const COMPLETED_DAYS: i64 = 90;

/// What the reader asked the list for.
#[derive(Clone, Debug)]
pub struct TaskQuery {
    pub view: TaskView,
    pub search: Option<String>,
    pub sort: Option<TaskSort>,
    /// TASKS-B05: the facets, which combine with the view and the search.
    pub priority: Option<TaskPriority>,
    pub due: Option<Date>,
}

/// The Tasks module's rules (ADR 0076). Handlers call these and nothing else.
#[async_trait]
pub trait TaskService: Send + Sync {
    /// One page of a view's top-level tasks, with the total (TASKS-B04, B06, B07).
    async fn list(&self, query: &TaskQuery) -> laravel::Result<Paginator<TaskRow>>;

    /// How many top-level tasks each view holds under the same search and facets (TASKS-B16).
    async fn counts(&self, query: &TaskQuery) -> laravel::Result<TaskCounts>;

    async fn default_view(&self) -> laravel::Result<TaskView>;

    /// One task by id, live or in the trash, for a handler to authorize before it is shown.
    async fn task(&self, id: Uuid) -> laravel::Result<Option<Task>>;

    /// The task as its record shows it, whether or not the current list holds it.
    async fn detail(&self, task: Task) -> laravel::Result<TaskDetail>;

    /// TASKS-B01: a new task goes to the inbox, at the end of its siblings. `None` when the parent
    /// it names cannot take a subtask (TASKS-I01).
    async fn create(&self, user: &User, input: NewTask) -> laravel::Result<Option<Task>>;

    /// TASKS-B12: saves the fields that were sent, if `input.revision` is still the task's.
    async fn update(&self, user: &User, task: &Task, input: EditTask) -> laravel::Result<Write>;

    /// TASKS-B11: moves the task to the trash under one operation id.
    async fn delete(&self, user: &User, task: &Task, input: DeleteTask) -> laravel::Result<Write>;

    /// EP-B36b: brings back what one delete operation removed, unless it changed since.
    async fn restore(&self, user: &User, task: &Task, input: RestoreTask) -> laravel::Result<Write>;

    /// EP-B21: moves every live task among `input.ids` to the trash under one operation id, and
    /// says how many went.
    async fn delete_many(&self, user: &User, input: DeleteTasks) -> laravel::Result<u64>;

    /// EP-B36b for a bulk delete: brings back every task the operation removed, and says how many.
    async fn restore_operation(&self, user: &User, op: Uuid) -> laravel::Result<u64>;

    /// TASKS-B02a: completes the task, and its open subtasks when `input.force` says so.
    async fn complete(&self, user: &User, task: &Task, input: CompleteTask) -> laravel::Result<Completion>;

    /// TASKS-B02b: puts every row of one completion back to the status it held, unless one changed since.
    async fn undo_completion(&self, user: &User, task: &Task, op: Uuid) -> laravel::Result<Write>;

    /// TASKS-B02b: a completed task becomes a next action again.
    async fn reopen(&self, user: &User, task: &Task, revision: i64) -> laravel::Result<Write>;

    /// TASKS-B17: how many top-level tasks are open.
    async fn open_count(&self) -> laravel::Result<u64>;

    /// TASKS-B08: a subtask becomes a task of its own, at the end of the top-level tasks.
    async fn promote(&self, user: &User, task: &Task, revision: i64) -> laravel::Result<Write>;

    /// TASKS-I05: puts the parent's live subtasks in the order given, which must name each one once.
    async fn reorder(&self, user: &User, parent: &Task, ids: &[Uuid]) -> laravel::Result<Write>;

    /// TASKS-B09: a new parent over the chosen top-level tasks, in the order given.
    async fn group(&self, user: &User, input: GroupTasks) -> laravel::Result<Grouping>;
}

/// How completing a task ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Completion {
    Done,
    Stale,
    /// Refused until the reader says the open subtasks go too; this is how many there are.
    OpenSubtasks(usize),
}

/// How a write that carries a revision ended (ADR 0095).
#[derive(Debug, PartialEq, Eq)]
pub enum Write {
    Done,
    /// The record changed after the revision the reader last saw.
    Stale,
    /// The change is one this route does not make (TASKS-B02).
    Refused,
}

/// One number per view, in the order the rail lists them.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct TaskCounts {
    pub all: u64,
    pub today: u64,
    pub overdue: u64,
    pub upcoming: u64,
    pub next: u64,
    pub waiting: u64,
    pub inbox: u64,
    pub someday: u64,
    pub completed: u64,
    pub trash: u64,
}

#[laravel::input(fills = Task)]
#[validate(authorize(TaskPolicy::create))]
pub struct NewTask {
    #[validate(required, max_length(500))]
    pub title: String,
    #[validate(max_length(50000))]
    pub description: Option<String>,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<Date>,
    /// TASKS-B08: the task this one is a subtask of.
    pub parent_id: Option<Uuid>,
}

/// The fields a save may carry; one that is left out keeps its value.
#[laravel::input]
#[validate(authenticated)]
pub struct EditTask {
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(500))]
    pub title: Sometimes<String>,
    #[validate(max_length(50000))]
    pub description: Sometimes<Option<String>>,
    pub status: Sometimes<TaskStatus>,
    pub priority: Sometimes<Option<TaskPriority>>,
    pub due_date: Sometimes<Option<Date>>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteTask {
    #[validate(required)]
    pub revision: i64,
    /// The id the reader's Undo will name. It is theirs to choose: it only ever groups rows.
    #[validate(required)]
    pub op: Uuid,
    #[validate(max_length(1000))]
    pub reason: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct CompleteTask {
    #[validate(required)]
    pub revision: i64,
    /// The id the reader's Undo will name.
    #[validate(required)]
    pub op: Uuid,
    /// Completes the open subtasks with it (TASKS-A03).
    #[serde(default)]
    pub force: bool,
}

#[laravel::input]
#[validate(authenticated)]
pub struct UndoCompletion {
    #[validate(required)]
    pub op: Uuid,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ReopenTask {
    #[validate(required)]
    pub revision: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct DeleteTasks {
    /// The id the reader's Undo will name.
    #[validate(required)]
    pub op: Uuid,
    #[validate(max_length(1000))]
    pub reason: Option<String>,
    /// At most 200: more than a reader selects by hand.
    #[validate(required, min_items(1), max_items(200))]
    pub ids: Vec<Uuid>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RestoreTask {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub op: Uuid,
}

/// A task as a list row shows it.
#[derive(Debug, Serialize)]
pub struct TaskRow {
    pub id: Uuid,
    /// What a write from the row names, such as its completion toggle (ADR 0095).
    pub revision: i64,
    pub title: String,
    pub description: Option<String>,
    pub status: TaskStatus,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<Date>,
    pub band: Option<Band>,
    /// How far its checklist is, when it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtasks: Option<Progress>,
}

/// A task as its record shows it.
#[derive(Debug, Serialize)]
pub struct TaskDetail {
    #[serde(flatten)]
    pub row: TaskRow,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
    /// The operation that deleted it, which Restore names.
    pub deleted_op_id: Option<Uuid>,
    /// TASKS-B08: its checklist, in order. For a task in the trash, the subtasks that went with it.
    pub subtasks: Vec<Subtask>,
    /// Subtasks trashed on their own, which the checklist offers to restore.
    pub deleted_subtasks: Vec<Subtask>,
}

impl TaskRow {
    fn of(task: Task, today: Date) -> Self {
        Self {
            band: band_of(task.status == TaskStatus::Completed, task.due_date, today),
            id: task.id,
            revision: task.revision,
            title: task.title,
            description: task.description,
            status: task.status,
            priority: task.priority,
            due_date: task.due_date,
            subtasks: None,
        }
    }
}

pub struct Tasks;

#[singleton(as = dyn TaskService)]
async fn tasks() -> laravel::Result<Tasks> {
    Ok(Tasks)
}

impl Tasks {
    /// ADR 0095: every write names the revision the reader last saw, and misses when it has moved.
    fn at_revision(task: &Task, revision: i64) -> Builder<Task> {
        Task::query().filter(Task::id.eq(task.id) & Task::revision.eq(revision))
    }

    /// EP-B36d: the audit log names who did what to which record, and why when they said.
    async fn record(user: &User, task: &Task, action: &str, reason: Option<String>) -> laravel::Result<()> {
        create!(AuditEntry {
            actor_id: user.id,
            action: action,
            subject_id: task.id,
            reason: reason,
        })
        .await?;

        Ok(())
    }

    /// The tasks one delete operation removed and nothing has restored.
    fn of_operation(op: Uuid) -> Builder<Task> {
        Task::query().filter(Task::trashed() & Task::deleted_op_id.eq(op))
    }

    /// The one definition of what a view holds: its rows and its count both come from here.
    fn in_view(view: TaskView, today: Date) -> Condition {
        let open = Task::live() & Task::status.ne(TaskStatus::Completed);

        let rows = match view {
            TaskView::All => open,
            TaskView::Inbox => open & Task::status.eq(TaskStatus::Inbox),
            TaskView::Next => open & Task::status.eq(TaskStatus::NextAction),
            TaskView::Waiting => open & Task::status.eq(TaskStatus::WaitingOn),
            TaskView::Someday => open & Task::status.eq(TaskStatus::Someday),
            TaskView::Today => open & Task::due_date.le(today),
            TaskView::Overdue => open & Task::due_date.lt(today),
            TaskView::Upcoming => open & Task::due_date.gt(today) & Task::due_date.le(today.saturating_add(7.days())),
            TaskView::Completed => {
                Task::live()
                    & Task::status.eq(TaskStatus::Completed)
                    & Task::completed_at.ge(laravel::now().minus(COMPLETED_DAYS.days()))
            }
            TaskView::Trash => Task::trashed(),
        };

        rows & Task::top_level()
    }

    /// TASKS-B06: the phrase is folded the same way the stored text was.
    fn matching(search: Option<&str>) -> Option<Condition> {
        let phrase = normalize(search?.trim());

        (!phrase.is_empty()).then(|| Task::search_text.contains(phrase))
    }

    fn ordered(query: Builder<Task>, view: TaskView, sort: Option<TaskSort>) -> Builder<Task> {
        // SQLite puts missing dates first, so a flag ahead of the date puts them last...
        let undated_last = || db::raw!("due_date is null");
        let by_priority = [
            TaskPriority::Urgent,
            TaskPriority::High,
            TaskPriority::Medium,
            TaskPriority::Low,
        ];

        let query = match (sort, view) {
            (Some(TaskSort::DueDate), _) => query.order_by(undated_last()).order_by(Task::due_date),
            (Some(TaskSort::Priority), _) => query.in_order_of(Task::priority, by_priority),
            (Some(TaskSort::Title), _) => query.order_by(Task::title),
            (Some(TaskSort::CreatedAt), _) => query.order_by(Task::created_at.desc()),
            (Some(TaskSort::UpdatedAt), _) => query.order_by(Task::updated_at.desc()),
            (None, TaskView::Completed) => query.order_by(Task::completed_at.desc()),
            (None, TaskView::Trash) => query.order_by(Task::deleted_at.desc()),
            // TASKS-B07: bands run in due-date order, so the date alone puts the rows in band order...
            (None, _) => query
                .order_by(undated_last())
                .order_by(Task::due_date)
                .in_order_of(Task::priority, by_priority)
                .order_by(Task::created_at.desc()),
        };

        query.order_by(Task::id.desc())
    }

    /// TASKS-B05, B06: what narrows every view alike. Rows and counts both come through here.
    fn narrowed(query: &TaskQuery) -> Builder<Task> {
        Task::query()
            .filter(Self::matching(query.search.as_deref()))
            .filter(query.priority.map(|priority| Task::priority.eq(priority)))
            .filter(query.due.map(|day| Task::due_date.eq(day)))
    }

    /// TASKS-B16: how many of the narrowed rows a view holds, as a column of one query.
    fn tally(view: TaskView, today: Date, name: &str) -> db::Selection {
        Self::in_view(view, today).into_expr().sum().alias(name)
    }
}

/// One row of sums; a sum over no rows is null.
#[derive(db::FromRow, Default)]
struct Tally {
    all: Option<i64>,
    today: Option<i64>,
    overdue: Option<i64>,
    upcoming: Option<i64>,
    next: Option<i64>,
    waiting: Option<i64>,
    inbox: Option<i64>,
    someday: Option<i64>,
    completed: Option<i64>,
    trash: Option<i64>,
}

#[async_trait]
impl TaskService for Tasks {
    async fn list(&self, query: &TaskQuery) -> laravel::Result<Paginator<TaskRow>> {
        let today = today()?;

        let rows = Self::narrowed(query).filter(Self::in_view(query.view, today));

        let page = Self::ordered(rows, query.view, query.sort)
            .with_count((Task::subtasks, Task::done_subtasks))
            .paginate(PAGE)
            .await?;

        Ok(page.map(|task| TaskRow {
            subtasks: Progress::of(&task),
            ..TaskRow::of(task, today)
        }))
    }

    async fn counts(&self, query: &TaskQuery) -> laravel::Result<TaskCounts> {
        let today = today()?;
        let count = |sum: Option<i64>| u64::try_from(sum.unwrap_or(0)).unwrap_or(0);

        // Every view is a condition over the same narrowed rows, so one pass counts them all...
        let views = [
            (TaskView::All, "all"),
            (TaskView::Today, "today"),
            (TaskView::Overdue, "overdue"),
            (TaskView::Upcoming, "upcoming"),
            (TaskView::Next, "next"),
            (TaskView::Waiting, "waiting"),
            (TaskView::Inbox, "inbox"),
            (TaskView::Someday, "someday"),
            (TaskView::Completed, "completed"),
            (TaskView::Trash, "trash"),
        ];
        let tally: Option<Tally> = Self::narrowed(query)
            .select_column(Task::id)
            .select(views.map(|(view, name)| Self::tally(view, today, name)))
            .first()
            .await?;
        let tally = tally.unwrap_or_default();

        Ok(TaskCounts {
            all: count(tally.all),
            today: count(tally.today),
            overdue: count(tally.overdue),
            upcoming: count(tally.upcoming),
            next: count(tally.next),
            waiting: count(tally.waiting),
            inbox: count(tally.inbox),
            someday: count(tally.someday),
            completed: count(tally.completed),
            trash: count(tally.trash),
        })
    }

    async fn default_view(&self) -> laravel::Result<TaskView> {
        let due = Task::query()
            .filter(Self::in_view(TaskView::Today, today()?))
            .exists()
            .await?;

        Ok(if due { TaskView::Today } else { TaskView::Next })
    }

    async fn task(&self, id: Uuid) -> laravel::Result<Option<Task>> {
        Task::find(id).await
    }

    async fn detail(&self, task: Task) -> laravel::Result<TaskDetail> {
        let today = today()?;
        let (subtasks, deleted_subtasks) = subtasks::checklist(&task, today).await?;

        Ok(TaskDetail {
            subtasks,
            deleted_subtasks,
            created_at: task.created_at,
            updated_at: task.updated_at,
            deleted_at: task.deleted_at,
            deleted_op_id: task.deleted_op_id,
            row: TaskRow::of(task, today),
        })
    }

    async fn create(&self, user: &User, input: NewTask) -> laravel::Result<Option<Task>> {
        if let Some(parent) = input.parent_id
            && !subtasks::takes_subtasks(parent).await?
        {
            return Ok(None);
        }

        let search_text = search_text(&input.title, input.description.as_deref());
        let sort_order = subtasks::next_order(input.parent_id).await?;

        let task = create!(Task {
            sort_order,
            search_text,
            created_by: user.id,
            updated_by: user.id,
            ..input
        })
        .await?;

        Ok(Some(task))
    }

    async fn update(&self, user: &User, task: &Task, input: EditTask) -> laravel::Result<Write> {
        if input.status.present() == Some(&TaskStatus::Completed) {
            return Ok(Write::Refused);
        }

        let title = input.title.present().unwrap_or(&task.title);
        let description = match input.description.present() {
            Some(description) => description.as_deref(),
            None => task.description.as_deref(),
        };

        let mut save = Self::at_revision(task, input.revision)
            .filter(Task::live())
            .update()
            .increment(Task::revision, 1)
            .updated_by(user.id)
            .search_text(search_text(title, description));

        if let Some(title) = input.title.present() {
            save = save.title(title.clone());
        }
        if let Some(description) = input.description.present() {
            save = save.description(description.clone());
        }
        if let Some(status) = input.status.present() {
            save = save.status(*status);
        }
        if let Some(priority) = input.priority.present() {
            save = save.priority(*priority);
        }
        if let Some(due_date) = input.due_date.present() {
            save = save.due_date(*due_date);
        }

        db::transaction(async |_| {
            if save.await? == 0 {
                return Ok(Write::Stale);
            }

            Self::record(user, task, "task.updated", None).await?;

            Ok(Write::Done)
        })
        .await
    }

    async fn delete(&self, user: &User, task: &Task, input: DeleteTask) -> laravel::Result<Write> {
        let delete = Self::at_revision(task, input.revision)
            .filter(Task::live())
            .update()
            .increment(Task::revision, 1)
            .deleted_at(laravel::now())
            .deleted_op_id(input.op)
            .updated_by(user.id);

        db::transaction(async |_| {
            if delete.await? == 0 {
                return Ok(Write::Stale);
            }

            subtasks::trash_under(user, &[task.id], input.op).await?;

            Self::record(user, task, "task.deleted", input.reason).await?;

            Ok(Write::Done)
        })
        .await
    }

    async fn restore(&self, user: &User, task: &Task, input: RestoreTask) -> laravel::Result<Write> {
        db::transaction(async |_| {
            let removed = Self::at_revision(task, input.revision)
                .filter(Task::deleted_op_id.eq(input.op))
                .exists()
                .await?;

            if !removed {
                return Ok(Write::Stale);
            }

            // TASKS-I04: the subtasks that went with it come back with it; one trashed earlier stays...
            let rows = Self::of_operation(input.op)
                .filter(Task::id.eq(task.id) | Task::parent_id.eq(task.id))
                .get()
                .await?;

            // A subtask cannot come back to a parent that is itself in the trash...
            if subtasks::restore(user, &rows).await? < rows.len() {
                return Ok(Write::Refused);
            }

            Ok(Write::Done)
        })
        .await
    }

    async fn delete_many(&self, user: &User, input: DeleteTasks) -> laravel::Result<u64> {
        // A delete loses nothing a reader wrote and can be undone, so it does not name revisions...
        let delete = Task::query()
            .filter(Task::id.is_in(&input.ids) & Task::live())
            .update()
            .increment(Task::revision, 1)
            .deleted_at(laravel::now())
            .deleted_op_id(input.op)
            .updated_by(user.id);

        db::transaction(async |_| {
            let deleted = delete.await?;

            for task in Self::of_operation(input.op).get().await? {
                Self::record(user, &task, "task.deleted", input.reason.clone()).await?;
            }

            subtasks::trash_under(user, &input.ids, input.op).await?;

            Ok(deleted)
        })
        .await
    }

    async fn restore_operation(&self, user: &User, op: Uuid) -> laravel::Result<u64> {
        db::transaction(async |_| {
            // Nothing edits a task in the trash, so what the operation removed is as it left it...
            let rows = Self::of_operation(op).get().await?;

            Ok(subtasks::restore(user, &rows).await? as u64)
        })
        .await
    }

    async fn complete(&self, user: &User, task: &Task, input: CompleteTask) -> laravel::Result<Completion> {
        completion::complete(user, task, input).await
    }

    async fn undo_completion(&self, user: &User, task: &Task, op: Uuid) -> laravel::Result<Write> {
        completion::undo(user, task, op).await
    }

    async fn reopen(&self, user: &User, task: &Task, revision: i64) -> laravel::Result<Write> {
        completion::reopen(user, task, revision).await
    }

    async fn open_count(&self) -> laravel::Result<u64> {
        Task::query()
            .filter(Self::in_view(TaskView::All, today()?))
            .count()
            .await
    }

    async fn promote(&self, user: &User, task: &Task, revision: i64) -> laravel::Result<Write> {
        subtasks::promote(user, task, revision).await
    }

    async fn reorder(&self, user: &User, parent: &Task, ids: &[Uuid]) -> laravel::Result<Write> {
        subtasks::reorder(user, parent, ids).await
    }

    async fn group(&self, user: &User, input: GroupTasks) -> laravel::Result<Grouping> {
        subtasks::group(user, input).await
    }
}
