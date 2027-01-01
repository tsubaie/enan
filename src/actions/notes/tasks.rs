use laravel::db::{self, IntoExpr};
use laravel::str::Uuid;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions::audit;
use crate::actions::tasks::{self, NewTask, Owner};
use crate::models::{Note, Task, TaskStatus, User, ViewerScope};
use crate::support::json_schema::Day;
use crate::support::tasks::{Band, band_of, past_cutoff, today};

const ATTACHABLE: u64 = 50;

/// NOTES-B09: a task as the note it came out of lists it.
#[derive(Debug, Serialize, JsonSchema)]
pub struct NoteTask {
    pub id: Uuid,
    pub revision: i64,
    pub title: String,
    pub status: TaskStatus,
    #[schemars(with = "Option<Day>")]
    pub due_date: Option<Date>,
    pub band: Option<Band>,
    pub owner: Option<Owner>,
}

#[derive(Debug, Serialize)]
pub struct Attachable {
    pub id: Uuid,
    pub title: String,
}

/// The note's tasks as it lists them: the open ones first, each group in the order it was added.
pub async fn list(note: &Note, viewer: Option<ViewerScope>) -> laravel::Result<Vec<NoteTask>> {
    let today = today()?;
    let past_cutoff = past_cutoff()?;
    let tasks = note
        .tasks()
        .filter(Task::directly_visible_to(viewer))
        .with(Task::owner)
        .order_by(Task::status.eq(TaskStatus::Completed).into_expr())
        .order_by(Task::created_at)
        .order_by(Task::id)
        .get()
        .await?;

    Ok(tasks
        .into_iter()
        .map(|task| NoteTask {
            band: band_of(task.status.is_finished(), task.due_date, today, past_cutoff),
            owner: task.owner.as_ref().map(Owner::from),
            id: task.id,
            revision: task.revision,
            title: task.title,
            status: task.status,
            due_date: task.due_date,
        })
        .collect())
}

/// TASKS-B22: the tasks a note can take: open, on their own, and from no note yet.
pub async fn attachable(viewer: Option<ViewerScope>) -> laravel::Result<Vec<Attachable>> {
    let tasks = Task::query()
        .filter(unlinked())
        .filter(Task::directly_visible_to(viewer))
        .doesnt_have(Task::subtasks)
        .order_by(Task::updated_at.desc())
        .order_by(Task::id)
        .limit(ATTACHABLE)
        .get()
        .await?;

    Ok(tasks
        .into_iter()
        .map(|task| Attachable {
            id: task.id,
            title: task.title,
        })
        .collect())
}

/// NOTES-B09: a new task that names this note. `None` when the note is in the trash.
pub async fn add(user: &User, note: &Note, title: String) -> laravel::Result<Option<Task>> {
    if note.deleted_at.is_some() {
        return Ok(None);
    }

    tasks::create(
        user,
        NewTask {
            title,
            description: None,
            status: TaskStatus::default(),
            priority: None,
            due_date: None,
            parent_id: None,
            owner_id: None,
            committee_id: None,
            source_note_id: Some(note.id),
        },
    )
    .await
}

/// TASKS-B22: whether the task now names the note. A task that is done, a subtask, or another
/// note's is refused, and so is a note in the trash.
pub async fn attach(user: &User, note: &Note, task: &Task) -> laravel::Result<bool> {
    if note.deleted_at.is_some() {
        return Ok(false);
    }

    let link = Task::query()
        .filter(Task::id.eq(task.id) & unlinked())
        .update()
        .increment(Task::revision, 1)
        .updated_by(user.id)
        .source_note_id(note.id);

    let change = audit::Changes::new().named(&task.title).reference(
        "source_note",
        None,
        Some(audit::Reference::new(note.id, &note.title)),
    );

    linked(user, task, "task.note_linked", change, link).await
}

/// Whether the task was this note's and no longer is.
pub async fn detach(user: &User, note: &Note, task: &Task) -> laravel::Result<bool> {
    let unlink = Task::query()
        .filter(Task::id.eq(task.id) & Task::source_note_id.eq(note.id))
        .update()
        .increment(Task::revision, 1)
        .updated_by(user.id)
        .source_note_id(None::<Uuid>);

    let change = audit::Changes::new().named(&task.title).reference(
        "source_note",
        Some(audit::Reference::new(note.id, &note.title)),
        None,
    );

    linked(user, task, "task.note_unlinked", change, unlink).await
}

fn unlinked() -> db::Condition {
    Task::open() & Task::top_level() & Task::source_note_id.is_null()
}

async fn linked(
    user: &User,
    task: &Task,
    action: &'static str,
    change: audit::Changes,
    write: impl IntoFuture<Output = laravel::Result<u64>>,
) -> laravel::Result<bool> {
    db::transaction(async |_| {
        if write.await? == 0 {
            return Ok(false);
        }

        audit::record_diff(user, action, task.id, change).await?;

        Ok(true)
    })
    .await
}
