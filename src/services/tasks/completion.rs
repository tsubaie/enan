use laravel::db::{self, Builder};
use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use super::{CompleteTask, Completion, Tasks, Write};
use crate::models::{Task, TaskCompletion, TaskCompletionItem, TaskStatus, User};
use crate::support::audit;

fn open_subtasks(task: &Task) -> Builder<Task> {
    Task::query().filter(Task::parent_id.eq(task.id) & Task::live() & Task::status.ne(TaskStatus::Completed))
}

/// Completes one row if it is still open at `revision`, and says whether it was.
async fn complete_row(user: &User, task: &Task, revision: i64) -> laravel::Result<bool> {
    let completed = Tasks::at_revision(task, revision)
        .filter(Task::live() & Task::status.ne(TaskStatus::Completed))
        .update()
        .increment(Task::revision, 1)
        .status(TaskStatus::Completed)
        .completed_at(laravel::now())
        .updated_by(user.id)
        .await?;

    Ok(completed > 0)
}

pub async fn complete(user: &User, task: &Task, input: CompleteTask) -> laravel::Result<Completion> {
    let subtasks = open_subtasks(task).get().await?;

    if !subtasks.is_empty() && !input.force {
        return Ok(Completion::OpenSubtasks(subtasks.len()));
    }

    db::transaction(async |_| {
        // The task the reader asked for goes first: if it has moved, nothing else is written...
        if !complete_row(user, task, input.revision).await? {
            return Ok(Completion::Stale);
        }

        create!(TaskCompletion {
            id: input.op,
            root_task_id: task.id,
            actor_id: user.id,
        })
        .await?;

        let mut changed = vec![(task, input.revision)];

        for subtask in &subtasks {
            // A subtask someone completed in the meantime is not this operation's to undo...
            if complete_row(user, subtask, subtask.revision).await? {
                changed.push((subtask, subtask.revision));
            }
        }

        for (row, revision) in changed {
            create!(TaskCompletionItem {
                completion_id: input.op,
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

    db::transaction(async |_| {
        let mut plan = Vec::with_capacity(items.len());

        // TASKS-B02b: every row is checked before any is written, so Undo never restores half...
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

        for (item, row) in plan {
            Tasks::at_revision(&row, row.revision)
                .update()
                .increment(Task::revision, 1)
                .status(item.previous_status)
                .completed_at(None::<Timestamp>)
                .updated_by(user.id)
                .await?;

            audit::record(user, "task.completion_undone", row.id, None).await?;
        }

        TaskCompletion::query()
            .filter(TaskCompletion::id.eq(op))
            .update()
            .undone_at(laravel::now())
            .await?;

        Ok(Write::Done)
    })
    .await
}

/// Reopen is the reader's own command, not an undo: it lands on next action wherever the task came from.
pub async fn reopen(user: &User, task: &Task, revision: i64) -> laravel::Result<Write> {
    let reopened = Tasks::at_revision(task, revision)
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
