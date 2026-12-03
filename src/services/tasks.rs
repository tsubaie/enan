use async_trait::async_trait;
use laravel::container::singleton;
use laravel::db::{self, Builder, Condition};
use laravel::model::create;
use laravel::pagination::Paginator;
use laravel::prelude::Dates;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use serde::Serialize;

use crate::models::{Task, TaskPolicy, TaskPriority, TaskStatus, User};
use crate::support::tasks::{Band, TaskSort, TaskView, band_of, normalize, search_text, today};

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
}

/// The Tasks module's rules (ADR 0076). Handlers call these and nothing else.
#[async_trait]
pub trait TaskService: Send + Sync {
    /// One page of a view's top-level tasks, with the total (TASKS-B04, B06, B07).
    async fn list(&self, query: &TaskQuery) -> laravel::Result<Paginator<TaskRow>>;

    /// How many top-level tasks each view holds under the same search (TASKS-B16).
    async fn counts(&self, search: Option<&str>) -> laravel::Result<TaskCounts>;

    /// TASKS-B18: Today when anything is due, otherwise Next action.
    async fn default_view(&self) -> laravel::Result<TaskView>;

    /// One task by id, whether or not the current list shows it; `None` when it does not exist.
    async fn find(&self, id: Uuid) -> laravel::Result<Option<TaskDetail>>;

    /// TASKS-B01: a new task goes to the inbox, at the end of its siblings.
    async fn create(&self, user: &User, input: NewTask) -> laravel::Result<Task>;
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
}

/// A task as a list row shows it.
#[derive(Debug, Serialize)]
pub struct TaskRow {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub status: TaskStatus,
    pub priority: Option<TaskPriority>,
    pub due_date: Option<Date>,
    pub band: Option<Band>,
}

/// A task as its record shows it.
#[derive(Debug, Serialize)]
pub struct TaskDetail {
    #[serde(flatten)]
    pub row: TaskRow,
    pub revision: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub deleted_at: Option<Timestamp>,
}

impl TaskRow {
    fn of(task: Task, today: Date) -> Self {
        Self {
            band: band_of(task.status == TaskStatus::Completed, task.due_date, today),
            id: task.id,
            title: task.title,
            description: task.description,
            status: task.status,
            priority: task.priority,
            due_date: task.due_date,
        }
    }
}

pub struct Tasks;

#[singleton(as = dyn TaskService)]
async fn tasks() -> laravel::Result<Tasks> {
    Ok(Tasks)
}

impl Tasks {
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
            // TASKS-B07: bands run in due-date order, so the date alone puts the rows in band order.
            (None, _) => query
                .order_by(undated_last())
                .order_by(Task::due_date)
                .in_order_of(Task::priority, by_priority)
                .order_by(Task::created_at.desc()),
        };

        query.order_by(Task::id.desc())
    }

    async fn count(view: TaskView, today: Date, search: Option<&str>) -> laravel::Result<u64> {
        Task::query()
            .filter(Self::in_view(view, today))
            .filter(Self::matching(search))
            .count()
            .await
    }
}

#[async_trait]
impl TaskService for Tasks {
    async fn list(&self, query: &TaskQuery) -> laravel::Result<Paginator<TaskRow>> {
        let today = today()?;

        let rows = Task::query()
            .filter(Self::in_view(query.view, today))
            .filter(Self::matching(query.search.as_deref()));

        let page = Self::ordered(rows, query.view, query.sort).paginate(PAGE).await?;

        Ok(page.map(|task| TaskRow::of(task, today)))
    }

    async fn counts(&self, search: Option<&str>) -> laravel::Result<TaskCounts> {
        let today = today()?;

        Ok(TaskCounts {
            all: Self::count(TaskView::All, today, search).await?,
            today: Self::count(TaskView::Today, today, search).await?,
            overdue: Self::count(TaskView::Overdue, today, search).await?,
            upcoming: Self::count(TaskView::Upcoming, today, search).await?,
            next: Self::count(TaskView::Next, today, search).await?,
            waiting: Self::count(TaskView::Waiting, today, search).await?,
            inbox: Self::count(TaskView::Inbox, today, search).await?,
            someday: Self::count(TaskView::Someday, today, search).await?,
            completed: Self::count(TaskView::Completed, today, search).await?,
            trash: Self::count(TaskView::Trash, today, search).await?,
        })
    }

    async fn default_view(&self) -> laravel::Result<TaskView> {
        let due = Task::query()
            .filter(Self::in_view(TaskView::Today, today()?))
            .exists()
            .await?;

        Ok(if due { TaskView::Today } else { TaskView::Next })
    }

    async fn find(&self, id: Uuid) -> laravel::Result<Option<TaskDetail>> {
        let today = today()?;

        Ok(Task::find(id).await?.map(|task| TaskDetail {
            revision: task.revision,
            created_at: task.created_at,
            updated_at: task.updated_at,
            deleted_at: task.deleted_at,
            row: TaskRow::of(task, today),
        }))
    }

    async fn create(&self, user: &User, input: NewTask) -> laravel::Result<Task> {
        let last: Option<i64> = Task::query()
            .filter(Task::live() & Task::top_level())
            .max(Task::sort_order)
            .await?;

        let search_text = search_text(&input.title, input.description.as_deref());

        create!(Task {
            sort_order: last.map_or(0, |order| order + 1),
            search_text,
            created_by: user.id,
            updated_by: user.id,
            ..input
        })
        .await
    }
}
