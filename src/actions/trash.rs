use std::time::Instant;

use laravel::db;
use laravel::time::ToSpan;
use serde_json::json;

use crate::actions::{assistant, audit, settings};
use crate::models::{AuditEntry, CommitteeMember, Kpi, KpiReading, KpiTarget};

/// ADMIN-B48: deletes for good what has been in the trash longer than `retention.trash_days`
/// (0 means never), with the item's own parts, and only while nothing else, live or trashed, still
/// links to it: such an item waits in the trash until that link is gone. No other row is changed.
/// shortcut: each module's table is named here one by one; add a new module's table when it lands.
pub async fn purge() -> laravel::Result<u64> {
    let started = Instant::now();
    let days = settings::whole("retention.trash_days").await?;

    if days == 0 {
        return Ok(0);
    }

    let before = (laravel::now() - i64::try_from(days).unwrap_or(3650).days()).timestamp();

    db::transaction(async |_| {
        let (mut tasks, mut notes, mut people, mut committees, mut kpis, mut objectives) = (0, 0, 0, 0, 0, 0);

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
                 AND NOT EXISTS (SELECT 1 FROM kpis k WHERE k.owner_id = people.id)
                 AND NOT EXISTS (SELECT 1 FROM note_person l WHERE l.person_id = people.id)"
            )
            .delete()
            .await?;

            // A committee waits for the tasks and notes that name it, an objective for its KPIs.
            let pass_committees = db::query!(
                "DELETE FROM committees WHERE deleted_at < {before}
                 AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.committee_id = committees.id)
                 AND NOT EXISTS (SELECT 1 FROM notes n WHERE n.committee_id = committees.id)"
            )
            .delete()
            .await?;
            let pass_kpis = Kpi::query().filter(Kpi::deleted_at.lt(before)).delete().await?;

            objectives += db::query!(
                "DELETE FROM objectives WHERE deleted_at < {before}
                 AND NOT EXISTS (SELECT 1 FROM kpis k WHERE k.objective_id = objectives.id)"
            )
            .delete()
            .await?;

            tasks += pass_tasks;
            committees += pass_committees;
            kpis += pass_kpis;
            notes += pass_notes;
            people += pass_people;

            if pass_tasks + pass_notes + pass_people + pass_committees + pass_kpis == 0 {
                break;
            }
        }

        // A KPI's readings and targets and a committee's roster go with it; the ones deleted on their own go by their own date.
        let committee_members = CommitteeMember::query()
            .filter(CommitteeMember::deleted_at.lt(before))
            .delete()
            .await?;
        let committee_decisions = db::query!(
            "DELETE FROM committee_decisions WHERE deleted_at < {before}
             AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.decision_id = committee_decisions.id)"
        )
        .delete()
        .await?;
        let readings = KpiReading::query()
            .filter(KpiReading::deleted_at.lt(before))
            .delete()
            .await?;
        let targets = KpiTarget::query()
            .filter(KpiTarget::deleted_at.lt(before))
            .delete()
            .await?;

        let assistant_threads = assistant::purge_trashed_threads(before).await?;

        // The item's own parts: comments on a record that no longer exists.
        db::query!(
            "DELETE FROM comments WHERE
             (entity_type = 'task' AND entity_id NOT IN (SELECT id FROM tasks))
             OR (entity_type = 'note' AND entity_id NOT IN (SELECT id FROM notes))
             OR (entity_type = 'person' AND entity_id NOT IN (SELECT id FROM people))
             OR (entity_type = 'kpi' AND entity_id NOT IN (SELECT id FROM kpis))"
        )
        .delete()
        .await?;

        let purged = tasks
            + notes
            + people
            + committees
            + committee_members
            + committee_decisions
            + kpis
            + objectives
            + readings
            + targets
            + assistant_threads;

        if purged > 0 {
            let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

            audit::record_change(
                None,
                "trash.purged",
                AuditEntry::WORKSPACE,
                json!({
                    "tasks": tasks, "notes": notes, "people": people, "committees": committees,
                    "committee_members": committee_members, "committee_decisions": committee_decisions,
                    "kpis": kpis, "objectives": objectives, "kpi_readings": readings,
                    "kpi_targets": targets, "assistant_threads": assistant_threads, "duration_ms": duration_ms,
                }),
            )
            .await?;
        }

        Ok(purged)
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
