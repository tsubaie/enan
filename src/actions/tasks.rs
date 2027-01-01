use laravel::auth::Authorizable;
use laravel::db::{self, Builder, Condition};
use laravel::model::create;
use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::task;
use laravel::time::civil::Date;
use laravel::time::{Timestamp, ToSpan};
use laravel::validation::{Sometimes, invalid};
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::committees::{self, CommitteeChoice};
use crate::actions::{audit, comments, embeddings};
use crate::events::TaskAssigned;
use crate::models::{Note, NotePolicy, Person, Task, TaskPolicy, TaskPriority, TaskStatus, User, ViewerScope};
use crate::support::embeddings::EmbeddingEntity;
use crate::support::json_schema::{Day, Moment};
use crate::support::tasks::{
    Band, TaskSort, TaskView, band_of, normalize, overdue_before, past_cutoff, search_text, today,
};

mod completion;
mod home;
mod subtasks;
mod trends;

pub use completion::{complete, open_subtasks, reopen, undo as undo_completion};
pub use home::{TaskHome, home, week_tasks};
pub use subtasks::{Grouping, Progress, Subtask, group, promote, reorder};
pub use trends::{PastDay, TaskTrends, past_days, trends};

const PAGE: u64 = 20;

const COMPLETED_DAYS: i64 = 90;

#[laravel::query]
#[derive(JsonSchema)]
pub struct TaskFilters {
    pub view: Option<TaskView>,
    #[validate(max_length(200))]
    pub q: Option<String>,
    pub sort: Option<TaskSort>,
    pub priority: Option<TaskPriority>,
    #[schemars(with = "Option<Day>")]
    pub due: Option<Date>,
    pub owner: Option<Uuid>,
    pub committee: Option<Uuid>,
    /// The web's open record; the API has an address for each.
    #[schemars(skip)]
    pub panel: Option<Uuid>,
}

impl TaskFilters {
    pub fn query(&self, default_view: TaskView, viewer: Option<ViewerScope>) -> TaskQuery {
        TaskQuery {
            view: self.view.unwrap_or(default_view),
            search: self.q.clone(),
            sort: self.sort,
            priority: self.priority,
            due: self.due,
            owner: self.owner,
            committee: self.committee,
            viewer,
        }
    }
}

#[laravel::input]
#[derive(JsonSchema)]
#[validate(authorize(TaskPolicy::view, route))]
pub struct AtRevision {
    #[validate(required)]
    pub revision: i64,
}

#[derive(Clone, Debug)]
pub struct TaskQuery {
    pub view: TaskView,
    pub search: Option<String>,
    pub sort: Option<TaskSort>,
    pub priority: Option<TaskPriority>,
    pub due: Option<Date>,
    pub owner: Option<Uuid>,
    pub committee: Option<Uuid>,
    pub viewer: Option<ViewerScope>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Completion {
    Done,
    Stale,
    OpenSubtasks(usize),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Write {
    Done,
    Stale,
    Refused,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct TaskCounts {
    pub all: u64,
    pub today: u64,
    pub overdue: u64,
    pub upcoming: u64,
    pub next: u64,
    pub waiting: u64,
    pub inbox: u64,
    pub someday: u64,
    pub snoozed: u64,
    pub completed: u64,
    pub closed: u64,
    pub trash: u64,
}

#[laravel::input(fills = Task)]
#[derive(Clone, JsonSchema)]
#[validate(authorize(TaskPolicy::create))]
pub struct NewTask {
    #[validate(required, max_length(500))]
    pub title: String,
    #[validate(max_length(50000))]
    pub description: Option<String>,
    #[serde(default)]
    #[validate(not_one_of([TaskStatus::Completed, TaskStatus::Closed]))]
    pub status: TaskStatus,
    pub priority: Option<TaskPriority>,
    #[schemars(with = "Option<Day>")]
    pub due_date: Option<Date>,
    pub parent_id: Option<Uuid>,
    /// TASKS-B10: only someone who can be given tasks.
    #[validate(exists(Person::id, filter = Person::assignable()))]
    pub owner_id: Option<Uuid>,
    /// COMM-B03, ACCESS-I05: checked in `add` after visibility so hidden and missing IDs match.
    pub committee_id: Option<Uuid>,
    /// NOTES-I05, ACCESS-I05: checked in `add` after visibility so hidden and missing IDs match.
    pub source_note_id: Option<Uuid>,
}

#[laravel::input]
#[derive(JsonSchema)]
#[validate(authorize(TaskPolicy::view, route))]
#[schemars(extend("required" = ["revision"]))]
pub struct EditTask {
    #[validate(required)]
    pub revision: i64,
    #[validate(required, max_length(500))]
    #[schemars(with = "String")]
    pub title: Sometimes<String>,
    #[validate(max_length(50000))]
    #[schemars(with = "Option<String>")]
    pub description: Sometimes<Option<String>>,
    #[schemars(with = "TaskStatus")]
    pub status: Sometimes<TaskStatus>,
    #[schemars(with = "Option<TaskPriority>")]
    pub priority: Sometimes<Option<TaskPriority>>,
    #[schemars(with = "Option<Day>")]
    pub due_date: Sometimes<Option<Date>>,
    #[validate(exists(Person::id, filter = Person::assignable()))]
    #[schemars(with = "Option<Uuid>")]
    pub owner_id: Sometimes<Option<Uuid>>,
    #[schemars(with = "Option<Uuid>")]
    pub committee_id: Sometimes<Option<Uuid>>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TaskRow {
    pub id: Uuid,
    pub revision: i64,
    pub title: String,
    pub description: Option<String>,
    pub status: TaskStatus,
    pub priority: Option<TaskPriority>,
    #[schemars(with = "Option<Day>")]
    pub due_date: Option<Date>,
    #[schemars(with = "Option<Day>")]
    pub snoozed_until: Option<Date>,
    pub band: Option<Band>,
    pub owner: Option<Owner>,
    pub committee: Option<CommitteeChoice>,
    /// TASKS-B22: the note the task came out of.
    pub source_note: Option<SourceNote>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtasks: Option<Progress>,
    /// True when the viewer only owns a subtask inside this parent task; all parent metadata is redacted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub subtask_only: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SourceNote {
    pub id: Uuid,
    pub title: String,
    /// NOTES-I06: a note in the trash still names its tasks.
    pub deleted: bool,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
pub struct Owner {
    pub id: Uuid,
    pub name: String,
    /// PEOPLE-B15: what the owner's mark is drawn from: the name its letters and default hue come from, and a chosen hue.
    pub full_name: String,
    pub color_hue: Option<i64>,
    pub initials: Option<String>,
    /// PEOPLE-I05: a person in the trash still owns their tasks.
    pub deleted: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TaskDetail {
    #[serde(flatten)]
    pub row: TaskRow,
    #[schemars(with = "Moment")]
    pub created_at: Timestamp,
    #[schemars(with = "Moment")]
    pub updated_at: Timestamp,
    #[schemars(with = "Option<Moment>")]
    pub deleted_at: Option<Timestamp>,
    pub deleted_op_id: Option<Uuid>,
    pub subtasks: Vec<Subtask>,
    pub deleted_subtasks: Vec<Subtask>,
    pub activity: Vec<audit::Activity>,
    pub comments: Vec<comments::Posted>,
    pub can_comment: bool,
    pub can_edit: bool,
    pub can_delete: bool,
    pub max_pinned_comments: usize,
}

impl From<&Person> for Owner {
    fn from(person: &Person) -> Self {
        Self {
            id: person.id,
            name: person.name().to_owned(),
            full_name: person.full_name.clone(),
            color_hue: person.color_hue,
            initials: person.initials.clone(),
            deleted: person.deleted_at.is_some(),
        }
    }
}

impl TaskRow {
    fn of(task: Task, today: Date, past_cutoff: bool) -> Self {
        Self {
            band: band_of(task.status.is_finished(), task.due_date, today, past_cutoff),
            owner: task.owner.try_loaded().and_then(Option::as_ref).map(Owner::from),
            committee: task
                .committee
                .try_loaded()
                .and_then(Option::as_ref)
                .map(CommitteeChoice::from),
            source_note: task
                .source_note
                .try_loaded()
                .and_then(Option::as_ref)
                .map(|note| SourceNote {
                    id: note.id,
                    title: note.title.clone(),
                    deleted: note.deleted_at.is_some(),
                }),
            id: task.id,
            revision: task.revision,
            title: task.title,
            description: task.description,
            status: task.status,
            priority: task.priority,
            due_date: task.due_date,
            snoozed_until: task.snoozed_until.filter(|&until| until > today),
            subtasks: None,
            subtask_only: false,
        }
    }

    fn for_viewer(task: Task, today: Date, past_cutoff: bool, viewer: Option<ViewerScope>) -> Self {
        if task.is_subtask_only_for(viewer) {
            return Self {
                id: task.id,
                revision: task.revision,
                title: task.title,
                description: None,
                status: TaskStatus::NextAction,
                priority: None,
                due_date: None,
                snoozed_until: None,
                band: None,
                owner: None,
                committee: None,
                source_note: None,
                subtasks: None,
                subtask_only: true,
            };
        }

        Self::of(task, today, past_cutoff)
    }

    /// A row of a list, with how far its subtasks are. The query has counted them.
    fn listed(task: Task, today: Date, past_cutoff: bool, viewer: Option<ViewerScope>) -> Self {
        let subtasks = (!task.is_subtask_only_for(viewer))
            .then(|| Progress::of(&task))
            .flatten();

        Self {
            subtasks,
            ..Self::for_viewer(task, today, past_cutoff, viewer)
        }
    }
}

pub async fn list(query: &TaskQuery, page: Option<u64>) -> laravel::Result<Paginator<TaskRow>> {
    list_page(query, PAGE, page).await
}

pub async fn list_page(query: &TaskQuery, per_page: u64, page: Option<u64>) -> laravel::Result<Paginator<TaskRow>> {
    let today = today()?;
    let past_cutoff = past_cutoff()?;

    let rows = narrowed(query, query.view)
        .filter(in_view(query.view, today, past_cutoff))
        .filter((query.view == TaskView::Completed).then(|| Task::completed_at.ge(completed_since(query))));

    let page = ordered(rows, query.view, query.sort)
        .with((Task::owner, Task::committee))
        .with_where(Task::source_note, Note::visible_to(query.viewer))
        .with_count((Task::subtasks, Task::done_subtasks))
        .paginate(per_page)
        .page(page)
        .await?;

    Ok(page.map(|task| TaskRow::listed(task, today, past_cutoff, query.viewer)))
}

/// COMM-B03: the first open tasks of a committee, as the tasks list orders and shows them.
pub async fn of_committee(committee: Uuid, viewer: Option<ViewerScope>) -> laravel::Result<Vec<TaskRow>> {
    let today = today()?;
    let past_cutoff = past_cutoff()?;
    let rows = Task::query()
        .filter(Task::committee_id.eq(committee) & in_view(TaskView::All, today, past_cutoff))
        .filter(Task::directly_visible_to(viewer));

    let tasks = ordered(rows, TaskView::All, None)
        .with(Task::owner)
        .with_where(Task::source_note, Note::visible_to(viewer))
        .with_count((Task::subtasks, Task::done_subtasks))
        .limit(PAGE)
        .get()
        .await?;

    Ok(tasks
        .into_iter()
        .map(|task| TaskRow::listed(task, today, past_cutoff, viewer))
        .collect())
}

pub async fn counts(query: &TaskQuery) -> laravel::Result<TaskCounts> {
    let today = today()?;
    let past_cutoff = past_cutoff()?;
    let late_before = overdue_before(today, past_cutoff);
    let week_end = today.saturating_add(7.days());
    let completed_since = completed_since(query);
    let count = |sum: Option<i64>| u64::try_from(sum.unwrap_or(0)).unwrap_or(0);

    // Unfiltered `All` for a scoped viewer includes `subtask_only` parents (`Task::visible_to`),
    // while every other view uses `directly_visible_to`.
    let separate_all = query.viewer.is_some() && is_unfiltered(query);

    let tally_query = narrowed(query, TaskView::Inbox)
        .filter(Task::top_level())
        .select_column(Task::id)
        .select([
            db::raw!(
                "count(*) filter (where deleted_at is null and status not in ('completed', 'closed') \
                 and (snoozed_until is null or snoozed_until <= {today}))"
            )
            .alias("all"),
            db::raw!(
                "count(*) filter (where deleted_at is null and status not in ('completed', 'closed') \
                 and (snoozed_until is null or snoozed_until <= {today}) and due_date <= {today})"
            )
            .alias("today"),
            db::raw!(
                "count(*) filter (where deleted_at is null and status not in ('completed', 'closed') \
                 and (snoozed_until is null or snoozed_until <= {today}) and due_date < {late_before})"
            )
            .alias("overdue"),
            db::raw!(
                "count(*) filter (where deleted_at is null and status not in ('completed', 'closed') \
                 and (snoozed_until is null or snoozed_until <= {today}) \
                 and due_date > {today} and due_date <= {week_end})"
            )
            .alias("upcoming"),
            db::raw!(
                "count(*) filter (where deleted_at is null and status = 'next_action' \
                 and (snoozed_until is null or snoozed_until <= {today}))"
            )
            .alias("next"),
            db::raw!(
                "count(*) filter (where deleted_at is null and status = 'waiting_on' \
                 and (snoozed_until is null or snoozed_until <= {today}))"
            )
            .alias("waiting"),
            db::raw!(
                "count(*) filter (where deleted_at is null and status = 'inbox' \
                 and (snoozed_until is null or snoozed_until <= {today}))"
            )
            .alias("inbox"),
            db::raw!(
                "count(*) filter (where deleted_at is null and status = 'someday' \
                 and (snoozed_until is null or snoozed_until <= {today}))"
            )
            .alias("someday"),
            db::raw!(
                "count(*) filter (where deleted_at is null and status not in ('completed', 'closed') \
                 and snoozed_until > {today})"
            )
            .alias("snoozed"),
            db::raw!(
                "count(*) filter (where deleted_at is null and status = 'completed' \
                 and completed_at >= {completed_since})"
            )
            .alias("completed"),
            db::raw!("count(*) filter (where deleted_at is null and status = 'closed')").alias("closed"),
            db::raw!("count(*) filter (where deleted_at is not null)").alias("trash"),
        ])
        .first::<Tally>();

    let (tally, all_override) = task::try_join!(tally_query, async {
        if separate_all {
            narrowed(query, TaskView::All)
                .filter(in_view(TaskView::All, today, past_cutoff))
                .count()
                .await
                .map(Some)
        } else {
            Ok(None)
        }
    })?;
    let tally = tally.unwrap_or_default();

    Ok(TaskCounts {
        all: all_override.unwrap_or_else(|| count(tally.all)),
        today: count(tally.today),
        overdue: count(tally.overdue),
        upcoming: count(tally.upcoming),
        next: count(tally.next),
        waiting: count(tally.waiting),
        inbox: count(tally.inbox),
        someday: count(tally.someday),
        snoozed: count(tally.snoozed),
        completed: count(tally.completed),
        closed: count(tally.closed),
        trash: count(tally.trash),
    })
}

pub async fn default_view(viewer: Option<ViewerScope>) -> laravel::Result<TaskView> {
    // ADMIN-B07: the view an administrator chose (`tasks.default_view`) wins over the one worked out.
    if let Some(view) = laravel::context::get_hidden::<TaskView>(crate::support::settings::TASKS_VIEW) {
        return Ok(view);
    }

    let due = Task::query()
        .filter(in_view(TaskView::Today, today()?, past_cutoff()?))
        .filter(Task::directly_visible_to(viewer))
        .exists()
        .await?;

    Ok(if due { TaskView::Today } else { TaskView::Next })
}

pub async fn detail(mut task: Task, viewer: &User, can_comment: bool) -> laravel::Result<TaskDetail> {
    let today = today()?;
    let scope = viewer.viewer_scope().await?;
    let subtask_only = task.is_subtask_only_for(scope);

    if subtask_only {
        let person_id = scope.and_then(|s| s.person_id);
        let (all_subtasks, _) = subtasks::checklist(viewer, &task, today).await?;
        let own_subtasks = all_subtasks
            .into_iter()
            .filter(|subtask| person_id.is_some() && subtask.row.owner.as_ref().map(|o| o.id) == person_id)
            .collect();

        return Ok(TaskDetail {
            subtasks: own_subtasks,
            deleted_subtasks: Vec::new(),
            activity: Vec::new(),
            comments: Vec::new(),
            can_comment: false,
            can_edit: false,
            can_delete: false,
            max_pinned_comments: comments::max_pinned(),
            created_at: task.created_at,
            updated_at: task.updated_at,
            deleted_at: task.deleted_at,
            deleted_op_id: None,
            row: TaskRow::for_viewer(task, today, past_cutoff()?, scope),
        });
    }

    let can_edit = viewer.can(TaskPolicy::update, &task).await?;
    let can_delete = viewer.can(TaskPolicy::delete, &task).await?;
    task.load((Task::owner, Task::committee)).await?;
    task.load_where(Task::source_note, Note::visible_to(scope)).await?;
    let (subtasks, deleted_subtasks) = subtasks::checklist(viewer, &task, today).await?;
    // The trashed ones too: when a subtask went to the trash is part of the record's history.
    let parts = Task::query()
        .filter(Task::parent_id.eq(task.id))
        .get()
        .await?
        .into_iter()
        .map(|subtask| audit::Part {
            id: subtask.id,
            name: subtask.title,
            added_at: subtask.created_at,
            added_by: subtask.created_by,
        })
        .collect();

    let created_at = task.created_at;
    let updated_at = task.updated_at;
    let deleted_at = task.deleted_at;
    let deleted_op_id = task.deleted_op_id;
    let row = TaskRow::of(task, today, past_cutoff()?);

    Ok(TaskDetail {
        subtasks,
        deleted_subtasks,
        activity: audit::history(row.id, created_at, "subtask", parts).await?,
        comments: comments::list("task", row.id, viewer).await?,
        can_comment,
        can_edit,
        can_delete,
        max_pinned_comments: comments::max_pinned(),
        created_at,
        updated_at,
        deleted_at,
        deleted_op_id,
        row,
    })
}

pub async fn open_record(user: &User, panel: Option<Uuid>) -> laravel::Result<Option<TaskDetail>> {
    let Some(id) = panel else {
        return Ok(None);
    };
    let Some(task) = Task::find(id).await? else {
        return Ok(None);
    };

    if !user.can(TaskPolicy::view, &task).await? {
        return Ok(None);
    }

    let can_comment = user.can(TaskPolicy::comment, &task).await?;

    detail(task, user, can_comment).await.map(Some)
}

/// Authorized task creation shared by the web handler and the MCP connector (MCP-B18).
pub async fn add(user: &User, input: NewTask) -> laravel::Result<Task> {
    user.authorize(TaskPolicy::create, ()).await?;

    if let Some(parent_id) = input.parent_id {
        match Task::find(parent_id).await? {
            Some(parent) => user.authorize(TaskPolicy::work, &parent).await?,
            None if !user.sees_all() => laravel::abort!(404),
            None => {}
        }
    }
    if let Some(committee_id) = input.committee_id {
        committees::authorize_work(user, committee_id).await?;
    }
    if let Some(note_id) = input.source_note_id {
        match Note::find(note_id).await? {
            Some(note) => {
                user.authorize(NotePolicy::update, &note).await?;
                if note.deleted_at.is_some() {
                    invalid!(source_note_id => "The selected source_note_id is invalid.");
                }
            }
            None if !user.sees_all() => laravel::abort!(404),
            None => invalid!(source_note_id => "The selected source_note_id is invalid."),
        }
    }

    let Some(task) = create(user, input).await? else {
        invalid!(parent_id => "rule_violation");
    };

    Ok(task)
}

/// Authorized task update shared by the web handler and the MCP connector (MCP-B18).
pub async fn change(user: &User, task: &Task, input: EditTask) -> laravel::Result<()> {
    user.authorize(TaskPolicy::update, task).await?;

    if let Some(Some(committee_id)) = input.committee_id.present()
        && Some(*committee_id) != task.committee_id
    {
        committees::authorize_work(user, *committee_id).await?;
    }

    settle(update(user, task, input).await?)
}

/// Authorized completion shared by the web handler and the MCP connector (MCP-B18).
pub async fn complete_for(
    user: &User,
    task: &Task,
    revision: i64,
    op: Uuid,
    force: bool,
) -> laravel::Result<Completion> {
    user.authorize(TaskPolicy::work, task).await?;

    complete(user, task, revision, op, force).await
}

/// Authorized reopening shared by the web handler and the MCP connector (MCP-B18).
pub async fn reopen_for(user: &User, task: &Task, revision: i64) -> laravel::Result<()> {
    user.authorize(TaskPolicy::work, task).await?;

    settle(reopen(user, task, revision).await?)
}

pub fn settle(write: Write) -> laravel::Result<()> {
    match write {
        Write::Done => Ok(()),
        Write::Stale => invalid!(revision => "conflict"),
        Write::Refused => invalid!(status => "rule_violation"),
    }
}

pub async fn create(user: &User, input: NewTask) -> laravel::Result<Option<Task>> {
    if let Some(parent) = input.parent_id
        && !subtasks::takes_subtasks(parent).await?
    {
        return Ok(None);
    }

    let search_text = search_text(&input.title, input.description.as_deref());
    let id = laravel::str::uuid7();
    let place = async |input: NewTask| {
        let sort_order = subtasks::next_order(input.parent_id).await?;

        create!(Task {
            id,
            sort_order,
            search_text: search_text.clone(),
            created_by: user.id,
            updated_by: user.id,
            ..input
        })
        .await
    };
    // A refused insert ends the transaction it is in, so inside one it gets a savepoint to go back to.
    let insert = async |input: NewTask| {
        if db::in_transaction()? {
            db::transaction(async |_| place(input).await).await
        } else {
            place(input).await
        }
    };

    // TASKS-I05: two members adding to one checklist at once pick the same position, so the one refused asks again.
    // The framework runs an insert again when the connection drops, so the refusal may be of this very
    // task, already saved.
    let task = match insert(input.clone()).await {
        Err(error) if db::is_unique_violation(&error) => match Task::find(id).await? {
            Some(saved) => saved,
            None => insert(input).await?,
        },
        task => task?,
    };

    if let Some(owner_id) = task.owner_id {
        TaskAssigned {
            task_id: task.id,
            owner_id,
            actor_id: user.id,
        }
        .dispatch()
        .await?;
    }

    embeddings::mark_dirty(EmbeddingEntity::Task, task.id).await?;

    Ok(Some(task))
}

pub async fn update(user: &User, task: &Task, input: EditTask) -> laravel::Result<Write> {
    if input.status.present().is_some_and(|status| status.is_finished()) {
        return Ok(Write::Refused);
    }

    let title = input.title.present().unwrap_or(&task.title);
    let description = match input.description.present() {
        Some(description) => description.as_deref(),
        None => task.description.as_deref(),
    };

    let mut save = at_revision(task, input.revision)
        .filter(Task::open())
        .update()
        .increment(Task::revision, 1)
        .updated_by(user.id)
        .search_text(search_text(title, description));

    let mut changed: Vec<(&'static str, audit::Changes)> = Vec::new();
    let named = || audit::Changes::new().named(title);

    if let Some(next) = input.title.present() {
        save = save.title(next.clone());
        if *next != task.title {
            changed.push((
                "task.title_changed",
                named().diff("title", Some(task.title.clone()), Some(next.clone())),
            ));
        }
    }
    if let Some(next) = input.description.present() {
        save = save.description(next.clone());
        if *next != task.description {
            changed.push((
                "task.description_changed",
                named().diff("description", task.description.clone(), next.clone()),
            ));
        }
    }
    if let Some(next) = input.status.present() {
        save = save.status(*next);
        if *next != task.status {
            changed.push((
                "task.status_changed",
                named().diff("status", audit::label(&task.status), audit::label(next)),
            ));
        }
    }
    if let Some(next) = input.priority.present() {
        save = save.priority(*next);
        if *next != task.priority {
            changed.push((
                "task.priority_changed",
                named().diff(
                    "priority",
                    task.priority.as_ref().and_then(audit::label),
                    next.as_ref().and_then(audit::label),
                ),
            ));
        }
    }
    if let Some(next) = input.due_date.present() {
        save = save.due_date(*next);
        if *next != task.due_date {
            changed.push((
                "task.due_date_changed",
                named().diff(
                    "due_date",
                    task.due_date.map(|d| d.to_string()),
                    next.map(|d| d.to_string()),
                ),
            ));
        }
    }
    let mut assigned = None;
    if let Some(next) = input.owner_id.present() {
        save = save.owner_id(*next);
        if *next != task.owner_id {
            assigned = *next;
            let from = audit::person(task.owner_id).await?;
            let to = audit::person(*next).await?;
            changed.push(("task.owner_changed", named().reference("owner", from, to)));
        }
    }
    if let Some(next) = input.committee_id.present() {
        save = save.committee_id(*next);
        if *next != task.committee_id {
            let from = audit::committee(task.committee_id).await?;
            let to = audit::committee(*next).await?;
            changed.push(("task.committee_changed", named().reference("committee", from, to)));
        }
    }
    if changed.is_empty() {
        changed.push(("task.updated", named()));
    }

    let outcome = db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(Write::Stale);
        }

        for (action, diff) in changed {
            audit::record_diff(user, action, task.id, diff).await?;
        }
        if let Some(owner_id) = assigned {
            TaskAssigned {
                task_id: task.id,
                owner_id,
                actor_id: user.id,
            }
            .dispatch()
            .await?;
        }

        Ok(Write::Done)
    })
    .await?;

    if outcome == Write::Done {
        embeddings::mark_dirty(EmbeddingEntity::Task, task.id).await?;
    }

    Ok(outcome)
}

pub async fn delete(
    user: &User,
    task: &Task,
    revision: i64,
    op: Uuid,
    reason: Option<String>,
) -> laravel::Result<Write> {
    let delete = at_revision(task, revision)
        .filter(Task::live())
        .update()
        .increment(Task::revision, 1)
        .deleted_at(laravel::now())
        .deleted_op_id(op)
        .updated_by(user.id);

    let outcome = db::transaction(async |_| {
        if delete.await? == 0 {
            return Ok(Write::Stale);
        }

        subtasks::trash_under(user, &[task.id], op).await?;

        audit::record_diff_with_reason(
            user,
            "task.deleted",
            task.id,
            reason,
            audit::Changes::new()
                .named(&task.title)
                .removed("title", Some(task.title.clone())),
        )
        .await?;

        Ok(Write::Done)
    })
    .await?;

    if outcome == Write::Done {
        let deleted_ids: Vec<Uuid> = of_operation(op).pluck(Task::id).await?;
        embeddings::delete_for(EmbeddingEntity::Task, &deleted_ids).await?;
    }

    Ok(outcome)
}

pub async fn restore(user: &User, task: &Task, revision: i64, op: Uuid) -> laravel::Result<Write> {
    let mut tx = db::begin().await?;
    let mut restored_ids = Vec::new();
    let outcome = tx
        .scope(async |_| {
            let removed = at_revision(task, revision)
                .filter(Task::deleted_op_id.eq(op))
                .exists()
                .await?;

            if !removed {
                return Ok(Write::Stale);
            }

            let rows = of_operation(op)
                .filter(Task::id.eq(task.id) | Task::parent_id.eq(task.id))
                .get()
                .await?;
            restored_ids = rows.iter().map(|row| row.id).collect();

            if subtasks::restore(user, &rows).await? < rows.len() {
                return Ok(Write::Refused);
            }

            Ok(Write::Done)
        })
        .await?;

    if outcome == Write::Done {
        tx.commit().await?;
        embeddings::mark_dirty_many(EmbeddingEntity::Task, &restored_ids).await?;
    } else {
        tx.rollback().await?;
    }

    Ok(outcome)
}

pub async fn delete_many(user: &User, op: Uuid, ids: &[Uuid], reason: Option<String>) -> laravel::Result<u64> {
    // A delete loses nothing a reader wrote and can be undone, so it does not name revisions...
    let query = Task::query()
        .filter(Task::id.is_in(ids) & Task::live())
        .filter(Task::editable_to(user));
    let delete = query
        .update()
        .increment(Task::revision, 1)
        .deleted_at(laravel::now())
        .deleted_op_id(op)
        .updated_by(user.id);

    let deleted = db::transaction(async |_| {
        let deleted = delete.await?;

        // A request that arrives twice has nothing left to delete, and must not audit the first one's rows again.
        if deleted == 0 {
            return Ok(0);
        }

        let deleted_tasks = of_operation(op)
            .filter(Task::id.is_in(ids) & Task::updated_by.eq(user.id))
            .get()
            .await?;
        let deleted_ids: Vec<Uuid> = deleted_tasks.iter().map(|task| task.id).collect();

        for task in deleted_tasks {
            audit::record(user, "task.deleted", task.id, reason.clone()).await?;
        }

        subtasks::trash_under(user, &deleted_ids, op).await?;

        Ok(deleted)
    })
    .await?;

    if deleted > 0 {
        let all_deleted_ids: Vec<Uuid> = of_operation(op).pluck(Task::id).await?;
        embeddings::delete_for(EmbeddingEntity::Task, &all_deleted_ids).await?;
    }

    Ok(deleted)
}

pub async fn restore_operation(user: &User, op: Uuid) -> laravel::Result<u64> {
    let (restored, restored_ids) = db::transaction(async |_| {
        let query = of_operation(op).filter(Task::editable_to(user));
        let rows = query.get().await?;
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let count = subtasks::restore(user, &rows).await? as u64;

        Ok((count, ids))
    })
    .await?;

    if restored > 0 {
        embeddings::mark_dirty_many(EmbeddingEntity::Task, &restored_ids).await?;
    }

    Ok(restored)
}

pub async fn snooze(user: &User, task: &Task, revision: i64, until: Date) -> laravel::Result<Write> {
    if task.parent_id.is_some() || until <= today()? {
        return Ok(Write::Refused);
    }

    let save = at_revision(task, revision)
        .filter(Task::open() & Task::top_level())
        .update()
        .increment(Task::revision, 1)
        .snoozed_until(until)
        .snoozed_by(user.id)
        .updated_by(user.id);

    db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(Write::Stale);
        }

        audit::record_diff(
            user,
            "task.snoozed",
            task.id,
            audit::Changes::new().named(&task.title).diff(
                "snoozed_until",
                task.snoozed_until.map(|day| day.to_string()),
                Some(until.to_string()),
            ),
        )
        .await?;

        Ok(Write::Done)
    })
    .await
}

pub async fn unsnooze(user: &User, task: &Task, revision: i64) -> laravel::Result<Write> {
    if task.snoozed_until.is_none() {
        return Ok(if task.revision == revision {
            Write::Done
        } else {
            Write::Stale
        });
    }

    let save = at_revision(task, revision)
        .filter(Task::open() & Task::top_level() & Task::snoozed_until.is_not_null())
        .update()
        .increment(Task::revision, 1)
        .snoozed_until(None::<Date>)
        .snoozed_by(None::<Uuid>)
        .updated_by(user.id);

    db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(Write::Stale);
        }

        audit::record_diff(
            user,
            "task.unsnoozed",
            task.id,
            audit::Changes::new()
                .named(&task.title)
                .removed("snoozed_until", task.snoozed_until.map(|day| day.to_string())),
        )
        .await?;

        Ok(Write::Done)
    })
    .await
}

pub async fn close(user: &User, task: &Task, revision: i64) -> laravel::Result<Write> {
    if task.parent_id.is_some() {
        return Ok(Write::Refused);
    }

    let save = at_revision(task, revision)
        .filter(Task::open() & Task::top_level())
        .update()
        .increment(Task::revision, 1)
        .status(TaskStatus::Closed)
        .closed_at(laravel::now())
        .snoozed_until(None::<Date>)
        .snoozed_by(None::<Uuid>)
        .updated_by(user.id);

    db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(Write::Stale);
        }

        audit::record_diff(user, "task.closed", task.id, audit::Changes::new().named(&task.title)).await?;

        Ok(Write::Done)
    })
    .await
}

pub async fn reopen_closed(user: &User, task: &Task, revision: i64) -> laravel::Result<Write> {
    let save = at_revision(task, revision)
        .filter(Task::live() & Task::top_level() & Task::status.eq(TaskStatus::Closed))
        .update()
        .increment(Task::revision, 1)
        .status(TaskStatus::NextAction)
        .closed_at(None::<Timestamp>)
        .updated_by(user.id);

    db::transaction(async |_| {
        if save.await? == 0 {
            return Ok(Write::Stale);
        }

        audit::record(user, "task.reopened", task.id, None).await?;

        Ok(Write::Done)
    })
    .await
}

pub async fn overdue_count(viewer: Option<ViewerScope>) -> laravel::Result<u64> {
    Task::query()
        .filter(in_view(TaskView::Overdue, today()?, past_cutoff()?))
        .filter(Task::directly_visible_to(viewer))
        .count()
        .await
}

fn at_revision(task: &Task, revision: i64) -> Builder<Task> {
    Task::query().filter(Task::id.eq(task.id) & Task::revision.eq(revision))
}

fn of_operation(op: Uuid) -> Builder<Task> {
    Task::query().filter(Task::trashed() & Task::deleted_op_id.eq(op))
}

fn in_view(view: TaskView, today: Date, past_cutoff: bool) -> Condition {
    let open = Task::active(today);

    let rows = match view {
        TaskView::All => open,
        TaskView::Inbox => open & Task::status.eq(TaskStatus::Inbox),
        TaskView::Next => open & Task::status.eq(TaskStatus::NextAction),
        TaskView::Waiting => open & Task::status.eq(TaskStatus::WaitingOn),
        TaskView::Someday => open & Task::status.eq(TaskStatus::Someday),
        TaskView::Today => open & Task::due_date.le(today),
        TaskView::Overdue => open & Task::due_date.lt(overdue_before(today, past_cutoff)),
        TaskView::Upcoming => open & Task::due_date.gt(today) & Task::due_date.le(today.saturating_add(7.days())),
        TaskView::Snoozed => Task::snoozed(today),
        TaskView::Completed => Task::live() & Task::status.eq(TaskStatus::Completed),
        TaskView::Closed => Task::live() & Task::status.eq(TaskStatus::Closed),
        TaskView::Trash => Task::trashed(),
    };

    rows & Task::top_level()
}

fn matching(search: Option<&str>) -> Option<Condition> {
    let phrase = normalize(search?.trim());

    (!phrase.is_empty()).then(|| Task::search_text.contains(phrase))
}

fn ordered(query: Builder<Task>, view: TaskView, sort: Option<TaskSort>) -> Builder<Task> {
    // A flag ahead of the date keeps the undated last in either direction...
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
        (None, TaskView::Snoozed) => query.order_by(Task::snoozed_until),
        (None, TaskView::Completed) => query.order_by(Task::completed_at.desc()),
        (None, TaskView::Closed) => query.order_by(Task::closed_at.desc()),
        (None, TaskView::Trash) => query.order_by(Task::deleted_at.desc()),
        (None, _) => query
            .order_by(undated_last())
            .order_by(Task::due_date)
            .in_order_of(Task::priority, by_priority)
            .order_by(Task::created_at.desc()),
    };

    query.order_by(Task::id.desc())
}

/// TASKS-B04: the whole list keeps the last 90 days; one committee's or one person's keeps them all, so
/// the completed count their records show is what their link opens.
fn completed_since(query: &TaskQuery) -> Timestamp {
    if query.committee.is_some() || query.owner.is_some() {
        Timestamp::UNIX_EPOCH
    } else {
        laravel::now().minus(COMPLETED_DAYS.days()).into()
    }
}

fn is_unfiltered(query: &TaskQuery) -> bool {
    query.priority.is_none()
        && query.due.is_none()
        && query.owner.is_none()
        && query.committee.is_none()
        && query.search.as_deref().is_none_or(|s| s.trim().is_empty())
}

fn narrowed(query: &TaskQuery, view: TaskView) -> Builder<Task> {
    // Only the unfiltered `All` view includes `subtask_only` parents; every status/due-date view or
    // parent-metadata facet uses `directly_visible_to` so parent due dates/status/priority never leak.
    let visibility = if view == TaskView::All && is_unfiltered(query) {
        Task::visible_to(query.viewer)
    } else {
        Task::directly_visible_to(query.viewer)
    };

    Task::query()
        .filter(visibility)
        .filter(matching(query.search.as_deref()))
        .filter(Task::priority.eq_if_some(query.priority))
        .filter(Task::due_date.eq_if_some(query.due))
        .filter(query.owner.map(of_owner))
        .filter(Task::committee_id.eq_if_some(query.committee))
}

/// TASKS-B05: what a person has: the tasks given to them, and the tasks holding an open subtask of theirs.
fn of_owner(owner: Uuid) -> Condition {
    let holding = Task::query()
        .select_column(Task::parent_id)
        .filter(Task::owner_id.eq(owner) & Task::open());

    Task::owner_id.eq(owner) | Task::id.is_in(holding)
}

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
    snoozed: Option<i64>,
    completed: Option<i64>,
    closed: Option<i64>,
    trash: Option<i64>,
}
