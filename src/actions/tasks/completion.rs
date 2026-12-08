use laravel::db::{self, Builder};
use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::{Timestamp, civil::Date};

use super::{Completion, Write, at_revision};
use crate::actions::audit;
use crate::models::{Task, TaskCompletion, TaskCompletionItem, TaskStatus, User};

fn open_subtasks(task: &Task) -> Builder<Task> {
    Task::query().filter(Task::parent_id.eq(task.id) & Task::live() & Task::status.ne(TaskStatus::Completed))
}

async fn complete_row(user: &User, task: &Task, revision: i64, alone: bool) -> laravel::Result<bool> {
    let mut row = at_revision(task, revision).filter(Task::live() & Task::status.ne(TaskStatus::Completed));

    if alone {
        // TASKS-A03 in the write itself, so a subtask added a moment ago still refuses it.
        row = row.filter(db::raw!(
            "not exists (select 1 from tasks subtask where subtask.parent_id = tasks.id \
             and subtask.deleted_at is null and subtask.status <> 'completed')"
        ));
    }

    let completed = row
        .update()
        .increment(Task::revision, 1)
        .status(TaskStatus::Completed)
        .completed_at(laravel::now())
        .snoozed_until(None::<Date>)
        .snoozed_by(None::<Uuid>)
        .updated_by(user.id)
        .await?;

    Ok(completed > 0)
}

pub async fn complete(user: &User, task: &Task, revision: i64, op: Uuid, force: bool) -> laravel::Result<Completion> {
    db::transaction(async |_| {
        if !complete_row(user, task, revision, !force).await? {
            let open = open_subtasks(task).count().await?;

            return Ok(match usize::try_from(open) {
                Ok(open) if open > 0 && !force => Completion::OpenSubtasks(open),
                _ => Completion::Stale,
            });
        }

        // Read after the parent's write, which holds the database: these rows no longer move.
        let subtasks = open_subtasks(task).get().await?;

        create!(TaskCompletion {
            id: op,
            root_task_id: task.id,
            actor_id: user.id,
        })
        .await?;

        let mut changed = vec![(task, revision)];

        for subtask in &subtasks {
            if complete_row(user, subtask, subtask.revision, false).await? {
                changed.push((subtask, subtask.revision));
            }
        }

        for (row, revision) in changed {
            create!(TaskCompletionItem {
                completion_id: op,
                task_id: row.id,
                previous_status: row.status,
                completed_revision: revision + 1,
            })
            .await?;

            audit::record(user, "task.completed", row.id, None).await?;
        }

        Ok(Completion::Done)
    })
    .await
}

pub async fn undo(user: &User, task: &Task, op: Uuid) -> laravel::Result<Write> {
    let completion = TaskCompletion::query()
        .filter(TaskCompletion::id.eq(op) & TaskCompletion::root_task_id.eq(task.id))
        .first()
        .await?;

    let Some(completion) = completion else {
        return Ok(Write::Stale);
    };

    // A second Undo is a replay of the first, not another write...
    if completion.undone_at.is_some() {
        return Ok(Write::Done);
    }

    let items = TaskCompletionItem::query()
        .filter(TaskCompletionItem::completion_id.eq(op))
        .get()
        .await?;

    let mut tx = db::begin().await?;
    let outcome = tx
        .scope(async |_| {
            let mut plan = Vec::with_capacity(items.len());

            for item in &items {
                let row = Task::query()
                    .filter(Task::id.eq(item.task_id) & Task::live() & Task::status.eq(TaskStatus::Completed))
                    .filter(Task::revision.eq(item.completed_revision))
                    .first()
                    .await?;

                match row {
                    Some(row) => plan.push((item, row)),
                    None => return Ok(Write::Stale),
                }
            }

            let marked = TaskCompletion::query()
                .filter(TaskCompletion::id.eq(op) & TaskCompletion::undone_at.is_null())
                .update()
                .undone_at(laravel::now())
                .await?;

            if marked == 0 {
                return Ok(Write::Done);
            }

            for (item, row) in plan {
                let updated = at_revision(&row, row.revision)
                    .update()
                    .increment(Task::revision, 1)
                    .status(item.previous_status)
                    .completed_at(None::<Timestamp>)
                    .updated_by(user.id)
                    .await?;

                if updated == 0 {
                    return Ok(Write::Stale);
                }

                audit::record(user, "task.completion_undone", row.id, None).await?;
            }

            Ok(Write::Done)
        })
        .await?;

    match outcome {
        Write::Done => tx.commit().await?,
        Write::Stale | Write::Refused => tx.rollback().await?,
    }

    Ok(outcome)
}

pub async fn reopen(user: &User, task: &Task, revision: i64) -> laravel::Result<Write> {
    let reopened = at_revision(task, revision)
        .filter(Task::live() & Task::status.eq(TaskStatus::Completed))
        .update()
        .increment(Task::revision, 1)
        .status(TaskStatus::NextAction)
        .completed_at(None::<Timestamp>)
        .updated_by(user.id);

    db::transaction(async |_| {
        if reopened.await? == 0 {
            return Ok(Write::Stale);
        }

        audit::record(user, "task.reopened", task.id, None).await?;

        Ok(Write::Done)
    })
    .await
}
