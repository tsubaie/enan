use std::collections::HashSet;

use laravel::db;
use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use super::{TaskRow, Write, at_revision};
use crate::actions::{audit, embeddings};
use crate::models::{Task, User};
use crate::support::embeddings::EmbeddingEntity;
use crate::support::tasks::search_text;

#[derive(Debug, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

impl Progress {
    pub fn of(task: &Task) -> Option<Self> {
        let total = task.subtasks.count();

        (total > 0).then(|| Self {
            done: task.done_subtasks.count(),
            total,
        })
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Subtask {
    #[serde(flatten)]
    pub row: TaskRow,
    pub deleted_op_id: Option<Uuid>,
    pub can_edit: bool,
    pub can_delete: bool,
}

#[derive(Debug)]
pub enum Grouping {
    Done(Uuid),
    Refused(Vec<String>),
}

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

pub async fn takes_subtasks(parent: Uuid) -> laravel::Result<bool> {
    Task::query()
        .filter(Task::id.eq(parent) & Task::live() & Task::top_level())
        .exists()
        .await
}

pub async fn checklist(viewer: &User, task: &Task, today: Date) -> laravel::Result<(Vec<Subtask>, Vec<Subtask>)> {
    let children = Task::query()
        .filter(Task::parent_id.eq(task.id))
        .with(Task::owner)
        .order_by(Task::sort_order)
        .order_by(Task::id)
        .get()
        .await?;

    let past_cutoff = crate::support::tasks::past_cutoff()?;
    let (mut shown, mut trashed) = (Vec::new(), Vec::new());

    for child in children {
        let with_parent = match task.deleted_op_id {
            Some(op) => child.deleted_op_id == Some(op),
            None => child.deleted_at.is_none(),
        };
        let is_creator = child.editable_by(viewer);
        let can_edit = is_creator && child.deleted_at.is_none() && !child.status.is_finished();
        let can_delete = is_creator && child.deleted_at.is_none();
        let subtask = Subtask {
            deleted_op_id: child.deleted_op_id,
            can_edit,
            can_delete,
            row: TaskRow::of(child, today, past_cutoff),
        };

        if with_parent {
            shown.push(subtask);
        } else if task.deleted_at.is_none() {
            trashed.push(subtask);
        }
    }

    Ok((shown, trashed))
}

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

        audit::record(user, "task.deleted", subtask.id, None).await?;
    }

    Ok(())
}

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

        let changed = usize::try_from(restore.await?).unwrap_or(0);
        if changed > 0 {
            restored += changed;
            audit::record(user, "task.restored", row.id, None).await?;
        }
    }

    Ok(restored)
}

pub async fn promote(user: &User, task: &Task, revision: i64) -> laravel::Result<Write> {
    db::transaction(async |_| {
        let parent = audit::task(task.parent_id).await?;
        let promoted = at_revision(task, revision)
            .filter(Task::live() & Task::parent_id.is_not_null())
            .update()
            .increment(Task::revision, 1)
            .parent_id(None::<Uuid>)
            .sort_order(next_order(None).await?)
            .updated_by(user.id)
            .await?;

        if promoted == 0 {
            return Ok(Write::Stale);
        }

        audit::record_diff(
            user,
            "task.promoted",
            task.id,
            audit::Changes::new()
                .named(&task.title)
                .reference("parent", parent, None),
        )
        .await?;

        Ok(Write::Done)
    })
    .await
}

pub async fn reorder(user: &User, parent: &Task, ids: &[Uuid]) -> laravel::Result<Write> {
    let subtasks = || Task::query().filter(Task::parent_id.eq(parent.id) & Task::live());

    let named: HashSet<Uuid> = ids.iter().copied().collect();

    db::transaction(async |_| {
        // Locked in one order, so two reorders at once wait their turn instead of blocking each other.
        let locked = subtasks().order_by(Task::id).lock_for_update().get().await?;
        let live: HashSet<Uuid> = locked.iter().map(|task| task.id).collect();

        if named != live || named.len() != ids.len() {
            return Ok(Write::Stale);
        }

        // TASKS-I05: positions are unique even mid-way, so every row first leaves the new range...
        for pass in [-(ids.len() as i64), 0] {
            for (position, id) in (0_i64..).zip(ids) {
                subtasks()
                    .filter(Task::id.eq(*id))
                    .update()
                    .sort_order(pass + position)
                    .await?;
            }
        }

        audit::record(user, "task.subtasks_reordered", parent.id, None).await?;

        Ok(Write::Done)
    })
    .await
}

pub async fn group(user: &User, title: String, ids: &[Uuid]) -> laravel::Result<Grouping> {
    let outcome = db::transaction(async |_| {
        // Locked, so none of them is trashed or grouped by someone else between the checks and the move.
        let chosen = Task::query()
            .filter(Task::id.is_in(ids))
            .filter(Task::editable_to(user))
            .order_by(Task::id)
            .lock_for_update()
            .get()
            .await?;
        // Match PostgreSQL's `tasks_depth_check()` trigger, which inspects all rows including trashed subtasks.
        let parents: HashSet<Uuid> = Task::query()
            .filter(Task::parent_id.is_in(ids))
            .get()
            .await?
            .iter()
            .filter_map(|subtask| subtask.parent_id)
            .collect();

        let refused: Vec<String> = chosen
            .iter()
            .filter(|task| task.deleted_at.is_some() || task.parent_id.is_some() || parents.contains(&task.id))
            .map(|task| task.title.clone())
            .collect();

        let distinct: HashSet<Uuid> = ids.iter().copied().collect();

        if !refused.is_empty() || chosen.len() != ids.len() || distinct.len() != ids.len() {
            return Ok(Grouping::Refused(refused));
        }

        // As in the original: the parent keeps the committee its tasks share, so the work stays counted there.
        let committee_id = chosen
            .first()
            .and_then(|first| first.committee_id)
            .filter(|shared| chosen.iter().all(|task| task.committee_id == Some(*shared)));

        let parent = create!(Task {
            sort_order: next_order(None).await?,
            search_text: search_text(&title, None),
            title: title,
            committee_id,
            created_by: user.id,
            updated_by: user.id,
        })
        .await?;

        for (position, id) in (0_i64..).zip(ids) {
            Task::query()
                .filter(Task::id.eq(*id))
                .update()
                .increment(Task::revision, 1)
                .parent_id(parent.id)
                .sort_order(position)
                .snoozed_until(None::<Date>)
                .snoozed_by(None::<Uuid>)
                .updated_by(user.id)
                .await?;
        }

        audit::record_diff(
            user,
            "task.grouped",
            parent.id,
            audit::Changes::new().named(&parent.title).about(
                "task",
                chosen.iter().map(|task| audit::Reference::new(task.id, &task.title)),
            ),
        )
        .await?;

        Ok(Grouping::Done(parent.id))
    })
    .await?;

    if let Grouping::Done(parent_id) = outcome {
        embeddings::mark_dirty(EmbeddingEntity::Task, parent_id).await?;
    }

    Ok(outcome)
}
