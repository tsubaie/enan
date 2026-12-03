use std::collections::{HashMap, HashSet};

use laravel::db;
use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

use super::{TaskRow, Tasks, Write};
use crate::models::{Task, TaskStatus, User};
use crate::support::tasks::search_text;

/// How far a checklist is (TASKS-B08).
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

/// One line of a record's checklist.
#[derive(Debug, Serialize)]
pub struct Subtask {
    #[serde(flatten)]
    pub row: TaskRow,
    /// The operation that trashed it, which its Restore names.
    pub deleted_op_id: Option<Uuid>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct PromoteTask {
    #[validate(required)]
    pub revision: i64,
}

#[laravel::input]
#[validate(authenticated)]
pub struct OrderSubtasks {
    #[validate(required, min_items(1), max_items(200))]
    pub ids: Vec<Uuid>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct GroupTasks {
    #[validate(required, max_length(500))]
    pub title: String,
    /// TASKS-B09: two or more, in the order they become subtasks.
    #[validate(required, min_items(2), max_items(200))]
    pub ids: Vec<Uuid>,
}

/// How grouping ended.
#[derive(Debug)]
pub enum Grouping {
    /// The id of the new parent.
    Done(Uuid),
    /// The titles of the chosen tasks that cannot become subtasks (TASKS-I01); empty when one of
    /// them no longer exists.
    Refused(Vec<String>),
}

/// The position after the last live sibling.
pub async fn next_order(parent: Option<Uuid>) -> laravel::Result<i64> {
    let siblings = match parent {
        Some(parent) => Task::parent_id.eq(parent),
        None => Task::top_level(),
    };

    let last: Option<i64> = Task::query()
        .filter(Task::live() & siblings)
        .max(Task::sort_order)
        .await?;

    Ok(last.map_or(0, |order| order + 1))
}

/// TASKS-I01: only a live top-level task takes subtasks.
pub async fn takes_subtasks(parent: Uuid) -> laravel::Result<bool> {
    Task::query()
        .filter(Task::id.eq(parent) & Task::live() & Task::top_level())
        .exists()
        .await
}

/// Checklist progress for the rows of one page, in one query.
pub async fn progress(parents: &[Uuid]) -> laravel::Result<HashMap<Uuid, Progress>> {
    let mut progress: HashMap<Uuid, Progress> = HashMap::new();

    if parents.is_empty() {
        return Ok(progress);
    }

    let subtasks = Task::query()
        .filter(Task::parent_id.is_in(parents) & Task::live())
        .get()
        .await?;

    for subtask in subtasks {
        if let Some(parent) = subtask.parent_id {
            let entry = progress.entry(parent).or_default();

            entry.total += 1;
            entry.done += u64::from(subtask.status == TaskStatus::Completed);
        }
    }

    Ok(progress)
}

/// The record's checklist, and the subtasks trashed on their own.
pub async fn checklist(task: &Task, today: Date) -> laravel::Result<(Vec<Subtask>, Vec<Subtask>)> {
    let children = Task::query()
        .filter(Task::parent_id.eq(task.id))
        .order_by(Task::sort_order)
        .order_by(Task::id)
        .get()
        .await?;

    let (mut shown, mut trashed) = (Vec::new(), Vec::new());

    for child in children {
        // A task in the trash shows what its Restore brings back; a live one shows what is live.
        let with_parent = match task.deleted_op_id {
            Some(op) => child.deleted_op_id == Some(op),
            None => child.deleted_at.is_none(),
        };
        let subtask = Subtask {
            deleted_op_id: child.deleted_op_id,
            row: TaskRow::of(child, today),
        };

        if with_parent {
            shown.push(subtask);
        } else if task.deleted_at.is_none() {
            trashed.push(subtask);
        }
    }

    Ok((shown, trashed))
}

/// TASKS-I04: the live subtasks of trashed tasks go with them, under the same operation.
pub async fn trash_under(user: &User, parents: &[Uuid], op: Uuid) -> laravel::Result<()> {
    let subtasks = Task::query()
        .filter(Task::parent_id.is_in(parents) & Task::live())
        .get()
        .await?;

    for subtask in &subtasks {
        Task::query()
            .filter(Task::id.eq(subtask.id))
            .update()
            .increment(Task::revision, 1)
            .deleted_at(laravel::now())
            .deleted_op_id(op)
            .updated_by(user.id)
            .await?;

        Tasks::record(user, subtask, "task.deleted", None).await?;
    }

    Ok(())
}

/// Brings trashed rows back and says how many came. A subtask whose parent stays in the trash is
/// left there; one that returns without its parent goes to the end of the checklist (TASKS-I05).
pub async fn restore(user: &User, rows: &[Task]) -> laravel::Result<usize> {
    let together: HashSet<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut restored = 0;

    for row in rows {
        let mut restore = Task::query()
            .filter(Task::id.eq(row.id) & Task::trashed())
            .update()
            .increment(Task::revision, 1)
            .deleted_at(None::<Timestamp>)
            .deleted_op_id(None::<Uuid>)
            .updated_by(user.id);

        if let Some(parent) = row.parent_id
            && !together.contains(&parent)
        {
            if !takes_subtasks(parent).await? {
                continue;
            }

            restore = restore.sort_order(next_order(Some(parent)).await?);
        }

        restored += usize::try_from(restore.await?).unwrap_or(0);

        Tasks::record(user, row, "task.restored", None).await?;
    }

    Ok(restored)
}

pub async fn promote(user: &User, task: &Task, revision: i64) -> laravel::Result<Write> {
    let promote = Tasks::at_revision(task, revision)
        .filter(Task::live() & Task::parent_id.is_not_null())
        .update()
        .increment(Task::revision, 1)
        .parent_id(None::<Uuid>)
        .sort_order(next_order(None).await?)
        .updated_by(user.id);

    db::transaction(async |_| {
        if promote.await? == 0 {
            return Ok(Write::Stale);
        }

        Tasks::record(user, task, "task.promoted", None).await
    })
    .await
}

pub async fn reorder(user: &User, parent: &Task, ids: &[Uuid]) -> laravel::Result<Write> {
    let subtasks = || Task::query().filter(Task::parent_id.eq(parent.id) & Task::live());

    let live: HashSet<Uuid> = subtasks().get().await?.iter().map(|task| task.id).collect();
    let named: HashSet<Uuid> = ids.iter().copied().collect();

    // A checklist that gained or lost a line since the reader saw it is not the one they ordered.
    if named != live || named.len() != ids.len() {
        return Ok(Write::Stale);
    }

    db::transaction(async |_| {
        // TASKS-I05: no two live subtasks share a position, even mid-way, so every row first
        // moves out of the range the new positions use.
        for pass in [-(ids.len() as i64), 0] {
            for (position, id) in (0_i64..).zip(ids) {
                subtasks()
                    .filter(Task::id.eq(*id))
                    .update()
                    .sort_order(pass + position)
                    .await?;
            }
        }

        Tasks::record(user, parent, "task.subtasks_reordered", None).await
    })
    .await
}

pub async fn group(user: &User, input: GroupTasks) -> laravel::Result<Grouping> {
    let chosen = Task::query().filter(Task::id.is_in(&input.ids)).get().await?;
    let parents: HashSet<Uuid> = Task::query()
        .filter(Task::parent_id.is_in(&input.ids) & Task::live())
        .get()
        .await?
        .iter()
        .filter_map(|subtask| subtask.parent_id)
        .collect();

    // TASKS-I01: a task that has subtasks, or is one, cannot go under a parent.
    let refused: Vec<String> = chosen
        .iter()
        .filter(|task| task.deleted_at.is_some() || task.parent_id.is_some() || parents.contains(&task.id))
        .map(|task| task.title.clone())
        .collect();

    let distinct: HashSet<Uuid> = input.ids.iter().copied().collect();

    if !refused.is_empty() || chosen.len() != input.ids.len() || distinct.len() != input.ids.len() {
        return Ok(Grouping::Refused(refused));
    }

    db::transaction(async |_| {
        let parent = create!(Task {
            sort_order: next_order(None).await?,
            search_text: search_text(&input.title, None),
            title: input.title,
            created_by: user.id,
            updated_by: user.id,
        })
        .await?;

        for (position, id) in (0_i64..).zip(&input.ids) {
            Task::query()
                .filter(Task::id.eq(*id))
                .update()
                .increment(Task::revision, 1)
                .parent_id(parent.id)
                .sort_order(position)
                .updated_by(user.id)
                .await?;
        }

        Tasks::record(user, &parent, "task.grouped", None).await?;

        Ok(Grouping::Done(parent.id))
    })
    .await
}
