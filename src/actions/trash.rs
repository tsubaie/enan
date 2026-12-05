use laravel::db;
use laravel::time::ToSpan;
use serde_json::json;

use crate::actions::{audit, settings};
use crate::models::AuditEntry;

/// ADMIN-B48: deletes for good what has been in the trash longer than `retention.trash_days`
/// (0 means never), with the item's own parts, and only while nothing else, live or trashed, still
/// links to it: such an item waits in the trash until that link is gone. No other row is changed.
/// shortcut: tasks, people and notes are named here one by one; add each new module's table (committees, KPIs) when it lands.
pub async fn purge() -> laravel::Result<u64> {
    let days = settings::whole("retention.trash_days").await?;

    if days == 0 {
        return Ok(0);
    }

    let before = laravel::now() - i64::try_from(days).unwrap_or(3650).days();

    db::transaction(async |_| {
        let (mut tasks, mut notes, mut people) = (0, 0, 0);

        // A parent goes only after its subtasks, and a note or person only after the tasks that name it.
        for _ in 0..10 {
            let pass_tasks = db::query!(
                "DELETE FROM tasks WHERE deleted_at < {before}
                 AND NOT EXISTS (SELECT 1 FROM tasks c WHERE c.parent_id = tasks.id)"
            )
            .delete()
            .await?;
            let pass_notes = db::query!(
                "DELETE FROM notes WHERE deleted_at < {before}
                 AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.source_note_id = notes.id)"
            )
            .delete()
            .await?;
            let pass_people = db::query!(
                "DELETE FROM people WHERE deleted_at < {before}
                 AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.owner_id = people.id)
                 AND NOT EXISTS (SELECT 1 FROM note_person l WHERE l.person_id = people.id)"
            )
            .delete()
            .await?;

            tasks += pass_tasks;
            notes += pass_notes;
            people += pass_people;

            if pass_tasks + pass_notes + pass_people == 0 {
                break;
            }
        }

        // The item's own parts: comments on a record that no longer exists.
        db::query!(
            "DELETE FROM comments WHERE
             (entity_type = 'task' AND entity_id NOT IN (SELECT id FROM tasks))
             OR (entity_type = 'note' AND entity_id NOT IN (SELECT id FROM notes))
             OR (entity_type = 'person' AND entity_id NOT IN (SELECT id FROM people))"
        )
        .delete()
        .await?;

        if tasks + notes + people > 0 {
            audit::record_change(
                None,
                "trash.purged",
                AuditEntry::WORKSPACE,
                json!({ "tasks": tasks, "notes": notes, "people": people }),
            )
            .await?;
        }

        Ok(tasks + notes + people)
    })
    .await
}

/// ADMIN-B72: sign-in entries older than thirty days are pruned; changes are never pruned.
pub async fn prune_sign_ins() -> laravel::Result<u64> {
    AuditEntry::query()
        .filter(AuditEntry::action.like("session.%") & AuditEntry::created_at.lt(laravel::now() - 30.days()))
        .delete()
        .await
}
