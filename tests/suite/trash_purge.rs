use app::actions::{assistant, settings, trash};
use app::jobs::PurgeTrash;
use app::models::{
    AssistantThread, AuditEntry, Comment, Committee, Kpi, KpiReading, Note, Objective, Person, Task, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn admin_b48_the_purge_deletes_what_outstayed_the_retention(app: Application) -> laravel::Result<()> {
    let old_task = Task::factory().trashed().create().await?;
    let old_note = Note::factory().trashed().create().await?;
    let old_person = Person::factory().named("Old").trashed().create().await?;
    let old_committee = Committee::factory().trashed().create().await?;
    let named = Committee::factory().trashed().create().await?;
    let live = Task::factory().of_committee(&named).create().await?;

    let member = User::factory().create().await?;
    let old_thread = assistant::create_thread(&member, None, None).await?.id;
    assistant::trash_thread(&member, AssistantThread::find_or_fail(old_thread).await?).await?;

    // Thirty days by default: at day 29 nothing goes.
    app.travel(29.days());
    assert_eq!(trash::purge().await?, 0);

    app.travel(2.days());
    let fresh = Task::factory().trashed().create().await?;

    app.job(PurgeTrash).await.assert_succeeded();

    assert!(Task::find(old_task.id).await?.is_none());
    assert!(Note::find(old_note.id).await?.is_none());
    assert!(Person::find(old_person.id).await?.is_none());
    assert!(Committee::find(old_committee.id).await?.is_none());
    assert!(AssistantThread::find(old_thread).await?.is_none());
    // COMM-I03: a committee a task still names waits in the trash.
    assert!(Committee::find(named.id).await?.is_some());
    assert!(Task::find(live.id).await?.is_some());
    assert!(Task::find(fresh.id).await?.is_some());

    let entry = AuditEntry::first_where(AuditEntry::action.eq("trash.purged"))
        .await?
        .expect("one entry for the run");

    // ADMIN-B48: made by nobody, with how many rows of each kind went and how long it took.
    assert_eq!(entry.actor_id, None);
    let mut details = entry.details.expect("details recorded");
    assert!(
        details
            .as_object_mut()
            .and_then(|map| map.remove("duration_ms"))
            .and_then(|v| v.as_u64())
            .is_some()
    );
    assert_eq!(
        details,
        json!({
            "tasks": 1, "notes": 1, "people": 1, "committees": 1, "committee_members": 0, "committee_decisions": 0,
            "kpis": 0, "objectives": 0, "kpi_readings": 0, "kpi_targets": 0,
            "assistant_threads": 1,
        })
    );

    Ok(())
}

#[laravel::test]
async fn admin_b48_an_item_something_still_links_to_waits_and_no_other_row_changes(
    app: Application,
) -> laravel::Result<()> {
    let owner = Person::factory().named("Owner").trashed().create().await?;
    let parent = Task::factory().trashed().create().await?;
    let child = Task::factory().subtask_of(&parent).owned_by(&owner).create().await?;

    app.travel(31.days());
    assert_eq!(trash::purge().await?, 0);

    // The live subtask still names its parent and its owner, so both stay, and it is untouched.
    assert!(Task::find(parent.id).await?.is_some());
    assert!(Person::find(owner.id).await?.is_some());
    let child = Task::find_or_fail(child.id).await?;
    assert_eq!((child.parent_id, child.owner_id), (Some(parent.id), Some(owner.id)));

    Ok(())
}

#[laravel::test]
async fn admin_b48_a_person_who_owns_a_live_kpi_waits_and_the_kpi_keeps_its_owner(
    app: Application,
) -> laravel::Result<()> {
    let owner = Person::factory().named("Owner").trashed().create().await?;
    let kpi = Kpi::factory().owned_by(&owner).create().await?;

    app.travel(31.days());
    assert_eq!(trash::purge().await?, 0);

    assert!(Person::find(owner.id).await?.is_some());
    assert_eq!(Kpi::find_or_fail(kpi.id).await?.owner_id, Some(owner.id));

    Ok(())
}

#[laravel::test]
async fn admin_b48_subtasks_comments_and_a_kpis_readings_go_with_what_is_purged(
    app: Application,
) -> laravel::Result<()> {
    let comment = async |task: &Task| {
        create!(Comment {
            entity_type: "task",
            entity_id: task.id,
            body: "a comment",
        })
        .await
    };
    let parent = Task::factory().trashed().create().await?;
    let child = Task::factory().subtask_of(&parent).trashed().create().await?;
    let live = Task::factory().create().await?;
    let (gone, kept) = (comment(&parent).await?, comment(&live).await?);
    let kpi = Kpi::factory().trashed().create().await?;
    let live_kpi = Kpi::factory().create().await?;
    let gone_kpi_comment = create!(Comment {
        entity_type: "kpi",
        entity_id: kpi.id,
        body: "a kpi comment",
    })
    .await?;
    let kept_kpi_comment = create!(Comment {
        entity_type: "kpi",
        entity_id: live_kpi.id,
        body: "a live kpi comment",
    })
    .await?;
    let reading = create!(KpiReading {
        kpi_id: kpi.id,
        reading_date: laravel::now().date(),
        value: "1".parse::<laravel::numeric::Decimal>()?,
    })
    .await?;

    app.travel(31.days());
    // The subtask goes in the first pass and its parent in the next: two tasks and the KPI.
    assert_eq!(trash::purge().await?, 3);

    assert!(Task::find(parent.id).await?.is_none() && Task::find(child.id).await?.is_none());
    assert!(Kpi::find(kpi.id).await?.is_none());
    assert!(KpiReading::find(reading.id).await?.is_none());
    // Only the comments of what was purged go.
    assert!(Comment::find(gone.id).await?.is_none());
    assert!(Comment::find(kept.id).await?.is_some());
    assert!(Comment::find(gone_kpi_comment.id).await?.is_none());
    assert!(Comment::find(kept_kpi_comment.id).await?.is_some());
    assert!(Task::find(live.id).await?.is_some());
    assert!(Kpi::find(live_kpi.id).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn admin_b48_a_purge_of_an_objective_alone_is_counted_and_audited(app: Application) -> laravel::Result<()> {
    let objective = Objective::factory().trashed().create().await?;

    app.travel(31.days());
    assert_eq!(trash::purge().await?, 1);

    assert!(Objective::find(objective.id).await?.is_none());

    let entry = AuditEntry::first_where(AuditEntry::action.eq("trash.purged"))
        .await?
        .expect("one entry for the run");

    assert_eq!(entry.details.expect("the counts")["objectives"], json!(1));

    Ok(())
}

#[laravel::test]
async fn admin_b48_a_retention_of_zero_means_never(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let task = Task::factory().trashed().create().await?;

    settings::update(&admin, "retention.trash_days", &json!(0))
        .await?
        .expect("saved");
    app.travel(4000.days());

    assert_eq!(trash::purge().await?, 0);
    assert!(Task::find(task.id).await?.is_some());

    Ok(())
}

#[laravel::test]
async fn admin_b72_sign_in_entries_older_than_thirty_days_are_pruned_and_changes_never(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app::actions::sign_in_methods::record(&admin, "password").await?;
    app::actions::audit::record_change(Some(&admin), "user.created", admin.id, json!({})).await?;

    app.travel(31.days());
    app::actions::sign_in_methods::record(&admin, "password").await?;

    assert_eq!(trash::prune_sign_ins().await?, 1);
    assert_eq!(AuditEntry::query().count().await?, 2);

    Ok(())
}
