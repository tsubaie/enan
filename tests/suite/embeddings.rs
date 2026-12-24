use app::actions::ai_settings::{self, ConnectInput, SemanticSearchAction};
use app::actions::committees::{self, EditCommittee, NewCommittee, NewCommitteeDecision, create_decision};
use app::actions::embeddings::{self, BatchOutcome, DirtyTarget, PersistStatus, PlanOutcome};
use app::actions::kpis::{self, NewKpi};
use app::actions::notes::{self, EditNote, NewNote};
use app::actions::people::{self, EditPerson, NewPerson};
use app::actions::settings as settings_actions;
use app::actions::tasks::{self, EditTask, NewTask};
use app::jobs::{BackfillEmbeddings, EmbedRecordBatch, PlanEmbeddingBatch, ReconcileEmbeddings};
use app::models::{
    AiProviderKind, AiRun, AiSlot, Committee, CommitteeScope, CommitteeStatus, DecisionStatus, Direction, Frequency,
    Kpi, Notification, NotificationKind, PersonKind, Task, TaskStatus, Unit, User,
};
use app::support::embeddings::{EmbeddingEntity, embedding_profile, render_task, sha256_hex};
use app::support::pgvector;
use laravel::ai;
use laravel::db::{self, Vector};
use laravel::http::client;
use laravel::queue;
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use serde_json::json;

async fn setup_semantic_search(admin: &User) -> laravel::Result<String> {
    let _http = client::fake().with("api.openai.com/v1/models", json!({ "data": [] }));

    ai_settings::connect(
        admin,
        ConnectInput {
            provider: AiProviderKind::Openai,
            api_key: Some("sk-stage3-test".to_owned()),
            base_url: None,
        },
    )
    .await?
    .expect("openai connected");

    ai_settings::choose_model(
        admin,
        AiSlot::EmbeddingPrimary,
        AiProviderKind::Openai,
        "text-embedding-3-small",
    )
    .await?
    .expect("embedding slot saved");

    settings_actions::update(admin, "ai.enabled", &json!(true))
        .await?
        .expect("ai enabled");

    let queue = queue::fake();
    ai_settings::update_semantic_search(admin, SemanticSearchAction::ApproveAndEnable)
        .await?
        .expect("semantic search enabled");
    queue.assert_pushed::<BackfillEmbeddings>();
    drop(queue);

    Ok(embedding_profile(AiProviderKind::Openai, "text-embedding-3-small"))
}

async fn count_rows(table: &str) -> laravel::Result<u64> {
    db::table(table).count().await
}

#[laravel::test]
async fn ai_b15_stage3_incremental_pipeline_indexes_all_six_modules_and_respects_egress_boundary(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let profile = setup_semantic_search(&admin).await?;

    let queue_fake = queue::fake();

    // Create live records across all 6 eligible modules via real domain actions.
    let person = people::create(
        &admin,
        NewPerson {
            full_name: "Nadia Al-Harbi".to_owned(),
            kind: PersonKind::Internal,
            notes: None,
            is_assignable: true,
            confirm_duplicate: false,
        },
    )
    .await?
    .expect("person created");
    people::update(
        &admin,
        &person,
        EditPerson {
            revision: person.revision,
            full_name: Sometimes::Missing,
            display_name: Sometimes::Present(Some("Nadia".to_owned())),
            honorific: Sometimes::Missing,
            organization: Sometimes::Present(Some("Finance Division".to_owned())),
            role_title: Sometimes::Present(Some("Budget Director".to_owned())),
            kind: Sometimes::Present(PersonKind::Internal),
            email: Sometimes::Present(Some("secret-nadia@example.local".to_owned())),
            phone: Sometimes::Present(Some("+966501234567".to_owned())),
            notes: Sometimes::Present(Some("Private HR dossier should never leave".to_owned())),
            tags: Sometimes::Missing,
            is_assignable: Sometimes::Missing,
            color_hue: Sometimes::Missing,
            initials: Sometimes::Missing,
        },
    )
    .await?;

    let committee = committees::create(
        &admin,
        NewCommittee {
            name: "Investment Committee".to_owned(),
            description: Some("Oversees capital allocations and strategic deals.".to_owned()),
            ownership: Some("CFO Office".to_owned()),
            scope: CommitteeScope::Internal,
            status: CommitteeStatus::Active,
        },
    )
    .await?
    .expect("committee created");

    let _decision = create_decision(
        &admin,
        &committee,
        NewCommitteeDecision {
            reference_code: Some("IC-2026-01".to_owned()),
            title: "Approve cloud migration funding".to_owned(),
            rationale: Some("Reduces annual infrastructure spend by 30%.".to_owned()),
            decision_date: None,
            status: DecisionStatus::PendingImplementation,
            source_note_id: None,
        },
    )
    .await?
    .expect("decision created");

    let task = tasks::create(
        &admin,
        NewTask {
            title: "Prepare Q4 financial allocation memo".to_owned(),
            description: Some("Coordinate with procurement before board sign-off.".to_owned()),
            status: TaskStatus::NextAction,
            priority: None,
            due_date: None,
            owner_id: None,
            parent_id: None,
            committee_id: Some(committee.id),
            source_note_id: None,
        },
    )
    .await?
    .expect("task created");

    // Long bilingual note exceeding chunk target so `note_chunks` produces >= 2 chunks with source offsets.
    let long_body = format!(
        "@Nadia Al-Harbi\n\n{}\n\n{}\n\n{}",
        "مناقشة الخطة الاستراتيجية لتطوير البنية التحتية وتقليل التكاليف التشغيلية خلال الربع القادم. ".repeat(14),
        "Detailed review of engineering reliability milestones and database indexing strategy. ".repeat(14),
        "Final action item near the bottom of the meeting minutes: sign vendor SLA before Thursday."
    );
    let note = notes::add(
        &admin,
        NewNote {
            title: "Quarterly Architecture Review".to_owned(),
            content: Some(long_body),
            note_type: None,
            note_date: None,
            committee_id: Some(committee.id),
        },
    )
    .await?;

    let kpi = kpis::create(
        &admin,
        NewKpi {
            name: "Cloud Cost Efficiency".to_owned(),
            unit: Unit::Percent,
            direction: Direction::Higher,
            frequency: Frequency::Quarterly,
            category: Some("Finance".to_owned()),
            objective_id: None,
            owner_id: None,
            notes: Some("Measures infrastructure savings year-over-year.".to_owned()),
            reminders_enabled: false,
        },
    )
    .await?;

    // Soft-deleted task must never be embedded.
    let trashed_task = tasks::create(
        &admin,
        NewTask {
            title: "Trashed secret draft task".to_owned(),
            description: Some("Deleted immediately before indexing.".to_owned()),
            status: TaskStatus::Inbox,
            priority: None,
            due_date: None,
            owner_id: None,
            parent_id: None,
            committee_id: None,
            source_note_id: None,
        },
    )
    .await?
    .expect("trashed task created");
    tasks::delete(
        &admin,
        &trashed_task,
        trashed_task.revision,
        laravel::str::uuid7(),
        None,
    )
    .await?;

    // Overview reports 0 indexed of 6 eligible records and `indexing_in_progress = true` before running the batch.
    let before_overview = ai_settings::overview().await?;
    assert_eq!(before_overview.semantic_search.total_eligible_records, 6);
    assert_eq!(before_overview.semantic_search.indexed_records, 0);
    assert!(before_overview.semantic_search.indexing_in_progress);

    // AI-B10: dirty planner job was pushed; now plan the dirty batch while queue is still faked so we can
    // prove budget is reserved BEFORE dispatching EmbedRecordBatch and the payload carries only opaque IDs.
    queue_fake.assert_pushed::<PlanEmbeddingBatch>();

    let planned = embeddings::plan_dirty_batch().await?;
    let (run_id, count) = match planned {
        PlanOutcome::Dispatched { run_id, count } => (run_id, count),
        other => panic!("expected Dispatched, got {other:?}"),
    };
    assert_eq!(count, 6);

    // Calling plan_dirty_batch a second time while those 6 rows hold an active lease must NOT double-bill.
    assert_eq!(embeddings::plan_dirty_batch().await?, PlanOutcome::NothingToDo);

    // Budget reservation happened BEFORE any provider call.
    let reserved_run = AiRun::find_or_fail(run_id).await?;
    assert_eq!(reserved_run.status, AiRun::STATUS_RESERVED);
    assert_eq!(reserved_run.capability, "embedding_index");
    assert!(reserved_run.reserved_micros > 0);

    // AI-B10: inspect serialized EmbedRecordBatch payload — must carry ONLY opaque IDs, never content/titles.
    let dispatched_items = std::cell::RefCell::new(None::<Vec<DirtyTarget>>);
    queue_fake.assert_pushed_where::<EmbedRecordBatch>(|job| {
        let serialized = serde_json::to_string(&job.items).expect("serialize items");
        assert!(!serialized.contains("Prepare Q4"));
        assert!(!serialized.contains("Nadia"));
        assert!(!serialized.contains("vendor SLA"));
        assert!(!serialized.contains("secret-nadia"));
        *dispatched_items.borrow_mut() = Some(job.items.clone());
        job.run_id == run_id && job.expected_profile == profile && job.items.len() == 6
    });
    let items = dispatched_items.into_inner().expect("captured items");
    drop(queue_fake);

    // Execute the pre-reserved batch against faked embeddings.
    let embed_fake = ai::fake_embeddings();
    let outcome = embeddings::execute_batch(run_id, "embedding_index", &profile, &items).await?;
    assert!(
        matches!(
            outcome,
            BatchOutcome::Completed {
                written: 6,
                discarded_stale: 0,
                deleted_missing: 0,
                ..
            }
        ),
        "unexpected batch outcome: {outcome:?}"
    );

    // Verify egress boundary: email, phone, private person notes, and trashed task were NEVER sent.
    embed_fake.assert_not_generated(|req| {
        req.contains("secret-nadia@example.local")
            || req.contains("+966501234567")
            || req.contains("Private HR dossier")
            || req.contains("Trashed secret draft task")
    });
    embed_fake.assert_generated(|req| req.dimensions == Some(1024));

    // Verify all 6 companion tables populated and overview progress bar now reports 6 / 6 complete.
    assert_eq!(count_rows("task_embeddings").await?, 1);
    assert_eq!(count_rows("person_embeddings").await?, 1);
    assert_eq!(count_rows("committee_embeddings").await?, 1);
    assert_eq!(count_rows("committee_decision_embeddings").await?, 1);
    assert_eq!(count_rows("kpi_embeddings").await?, 1);
    assert!(
        count_rows("note_chunks").await? >= 2,
        "long note should produce >= 2 chunks"
    );
    assert_eq!(count_rows("embedding_dirty_records").await?, 0);

    let after_overview = ai_settings::overview().await?;
    assert_eq!(after_overview.semantic_search.total_eligible_records, 6);
    assert_eq!(after_overview.semantic_search.indexed_records, 6);
    assert!(!after_overview.semantic_search.indexing_in_progress);

    // Verify `note_chunks` source offsets point into the note's content and atomic replacement shrinks chunks on edit.
    let initial_chunks = count_rows("note_chunks").await?;
    let max_char_end: i32 = db::query!("SELECT MAX(char_end) FROM note_chunks WHERE note_id = {note.id}")
        .scalar()
        .await?
        .unwrap_or(0);
    assert!(max_char_end > 1600);

    // Run `ai_runs` check: run is settled as completed.
    let settled_run = AiRun::find_or_fail(run_id).await?;
    assert_eq!(settled_run.status, AiRun::STATUS_COMPLETED);
    assert!(settled_run.settled_at.is_some());

    // Edit the long note down to a short single paragraph -> atomic chunk replacement leaves exactly 1 chunk.
    notes::change(
        &admin,
        &note,
        EditNote {
            revision: note.revision,
            title: Sometimes::Missing,
            content: Sometimes::Present(Some("Short replacement summary.".to_owned())),
            note_type: Sometimes::Missing,
            note_date: Sometimes::Missing,
            committee_id: Sometimes::Missing,
            tags: Sometimes::Missing,
        },
    )
    .await?;
    assert!(initial_chunks >= 2);
    assert_eq!(count_rows("note_chunks").await?, 1);

    // Deleting a committee removes both the committee's embedding and its decision's embedding immediately.
    let live_committee = Committee::find_or_fail(committee.id).await?;
    committees::delete(&admin, &live_committee, live_committee.revision, laravel::str::uuid7()).await?;
    assert_eq!(count_rows("committee_embeddings").await?, 0);
    assert_eq!(count_rows("committee_decision_embeddings").await?, 0);

    // Deleting a task and KPI removes their embeddings immediately.
    let live_task = Task::find_or_fail(task.id).await?;
    tasks::delete(&admin, &live_task, live_task.revision, laravel::str::uuid7(), None).await?;
    assert_eq!(count_rows("task_embeddings").await?, 0);

    let live_kpi = Kpi::find_or_fail(kpi.id).await?;
    kpis::delete(&admin, &live_kpi, live_kpi.revision, laravel::str::uuid7()).await?;
    assert_eq!(count_rows("kpi_embeddings").await?, 0);

    // Clear search index wipes all remaining companion tables cleanly.
    ai_settings::clear_semantic_index(&admin).await?;
    assert_eq!(count_rows("person_embeddings").await?, 0);
    assert_eq!(count_rows("note_chunks").await?, 0);
    assert_eq!(count_rows("embedding_dirty_records").await?, 0);

    let _ = app;
    Ok(())
}

#[laravel::test]
async fn ai_b15_stage3_backfill_cap_reconciliation_cache_zero_and_profile_change_guard(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    // Create records BEFORE enabling semantic search (so dirty table starts empty).
    let committee = committees::create(
        &admin,
        NewCommittee {
            name: "Audit Committee".to_owned(),
            description: Some("Reviews internal controls.".to_owned()),
            ownership: None,
            scope: CommitteeScope::Internal,
            status: CommitteeStatus::Active,
        },
    )
    .await?
    .expect("committee created");

    let task = tasks::create(
        &admin,
        NewTask {
            title: "Update vendor compliance checklist".to_owned(),
            description: Some("Annual security attestation review.".to_owned()),
            status: TaskStatus::Inbox,
            priority: None,
            due_date: None,
            owner_id: None,
            parent_id: None,
            committee_id: Some(committee.id),
            source_note_id: None,
        },
    )
    .await?
    .expect("task created");

    let profile = setup_semantic_search(&admin).await?;
    let embed_fake = ai::fake_embeddings();

    // Enforce dedicated backfill spending cap BEFORE dispatching any paid call.
    settings_actions::update(&admin, "ai.semantic_backfill_budget_micros", &json!(1))
        .await?
        .expect("backfill cap saved");
    settings_actions::update(&admin, "ai.monthly_budget_micros", &json!(10_000_000))
        .await?
        .expect("monthly cap saved");

    let refused = embeddings::plan_backfill_batch().await?;
    assert_eq!(refused, PlanOutcome::BudgetRefused("backfill_budget_exceeded"));
    embed_fake.assert_nothing_generated();

    // Backfill cap refusal must NOT fire the workspace-wide monthly budget alarm.
    let budget_alarms = Notification::query()
        .filter(Notification::kind.eq(NotificationKind::AiBudgetReached))
        .count()
        .await?;
    assert_eq!(budget_alarms, 0);

    // Raise backfill cap and run synchronous CLI backfill (`laravel embeddings:backfill`).
    settings_actions::update(&admin, "ai.semantic_backfill_budget_micros", &json!(1_000_000))
        .await?
        .expect("backfill cap raised");

    let report = embeddings::backfill_all_sync().await?;
    assert_eq!(report.records_written, 2);
    assert_eq!(report.stopped_reason, None);
    assert_eq!(count_rows("task_embeddings").await?, 1);
    assert_eq!(count_rows("committee_embeddings").await?, 1);

    // Changing a non-indexed field (task status) bumps revision without stalling backfill for other records.
    let live_task = Task::find_or_fail(task.id).await?;
    tasks::update(
        &admin,
        &live_task,
        EditTask {
            revision: live_task.revision,
            title: Sometimes::Missing,
            description: Sometimes::Missing,
            status: Sometimes::Present(TaskStatus::WaitingOn),
            priority: Sometimes::Missing,
            due_date: Sometimes::Missing,
            owner_id: Sometimes::Missing,
            committee_id: Sometimes::Missing,
        },
    )
    .await?;
    assert_eq!(embeddings::plan_backfill_batch().await?, PlanOutcome::NothingToDo);

    // Cache hit settles 0 micros: clear stored vector for identical text and re-embed via backfill.
    db::table("task_embeddings")
        .filter(db::col("task_id").eq(task.id))
        .delete()
        .await?;
    let queue_fake = queue::fake();
    let PlanOutcome::Dispatched {
        run_id: cached_run_id, ..
    } = embeddings::plan_backfill_batch().await?
    else {
        panic!("expected cached backfill dispatch");
    };
    // Concurrent backfill trigger skips while a backfill run is already reserved.
    assert_eq!(embeddings::plan_backfill_batch().await?, PlanOutcome::Skipped);
    drop(queue_fake);

    let cached_outcome = embeddings::execute_batch(
        cached_run_id,
        "embedding_backfill",
        &profile,
        &[DirtyTarget {
            entity_type: EmbeddingEntity::Task.as_str().to_owned(),
            entity_id: task.id,
            snapshot_at: laravel::now().into(),
        }],
    )
    .await?;
    assert!(matches!(
        cached_outcome,
        BatchOutcome::Completed {
            written: 1,
            cache_hits: 1,
            ..
        }
    ));
    let cached_run = AiRun::find_or_fail(cached_run_id).await?;
    assert_eq!(cached_run.status, AiRun::STATUS_COMPLETED);
    assert_eq!(cached_run.actual_micros, 0);

    let old_task_hash: String = db::query!("SELECT content_hash FROM task_embeddings WHERE task_id = {task.id}")
        .scalar()
        .await?
        .expect("task hash present");

    // Advance clock 5 seconds so `committees.updated_at > task_embeddings.embedded_at`, then rename the committee.
    app.travel(5.seconds());
    let live_committee = Committee::find_or_fail(committee.id).await?;
    committees::update(
        &admin,
        &live_committee,
        EditCommittee {
            revision: live_committee.revision,
            name: Sometimes::Present("Risk and Audit Committee".to_owned()),
            description: Sometimes::Missing,
            ownership: Sometimes::Missing,
            scope: Sometimes::Missing,
            status: Sometimes::Missing,
        },
    )
    .await?;

    // Scheduled reconciliation detects the linked committee rename and re-indexes the task.
    app.job(ReconcileEmbeddings).await.assert_succeeded();

    let new_task_hash: String = db::query!("SELECT content_hash FROM task_embeddings WHERE task_id = {task.id}")
        .scalar()
        .await?
        .expect("updated task hash present");
    assert_ne!(
        old_task_hash, new_task_hash,
        "reconciliation should re-index task after its linked committee was renamed"
    );

    // Mid-flight profile mismatch guard: a batch reserved for an older profile settles Cancelled and writes nothing.
    let queue_fake = queue::fake();
    let stale_task = tasks::create(
        &admin,
        NewTask {
            title: "Stale profile test task".to_owned(),
            description: None,
            status: TaskStatus::Inbox,
            priority: None,
            due_date: None,
            owner_id: None,
            parent_id: None,
            committee_id: None,
            source_note_id: None,
        },
    )
    .await?
    .expect("stale task created");
    let PlanOutcome::Dispatched { run_id, .. } = embeddings::plan_dirty_batch().await? else {
        panic!("expected dispatched dirty batch");
    };
    drop(queue_fake);

    let stale_target = vec![DirtyTarget {
        entity_type: EmbeddingEntity::Task.as_str().to_owned(),
        entity_id: stale_task.id,
        snapshot_at: laravel::now().into(),
    }];
    let stale_outcome = embeddings::execute_batch(
        run_id,
        "embedding_index",
        "gemini|gemini-embedding-001|d1024|asymmetric|r1|c1",
        &stale_target,
    )
    .await?;
    assert_eq!(stale_outcome, BatchOutcome::Cancelled("profile_changed"));
    assert_eq!(AiRun::find_or_fail(run_id).await?.status, AiRun::STATUS_CANCELLED);
    let stale_exists: bool = db::query!("SELECT EXISTS(SELECT 1 FROM task_embeddings WHERE task_id = {stale_task.id})")
        .scalar()
        .await?
        .unwrap_or(false);
    assert!(!stale_exists);

    Ok(())
}

#[laravel::test]
async fn ai_b15_stage3_provider_failure_and_dimension_mismatch_settle_and_release_dirty_lease(
    _app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let profile = setup_semantic_search(&admin).await?;

    let queue_fake = queue::fake();
    let task = tasks::create(
        &admin,
        NewTask {
            title: "Resilience test task".to_owned(),
            description: Some("Verifies failure settlement and lease release.".to_owned()),
            status: TaskStatus::Inbox,
            priority: None,
            due_date: None,
            owner_id: None,
            parent_id: None,
            committee_id: None,
            source_note_id: None,
        },
    )
    .await?
    .expect("task created");
    let PlanOutcome::Dispatched { run_id, .. } = embeddings::plan_dirty_batch().await? else {
        panic!("expected dirty dispatch");
    };
    drop(queue_fake);

    let reserved_micros = AiRun::find_or_fail(run_id).await?.reserved_micros;
    assert!(reserved_micros > 0);

    // Provider transport failure settles `failed` with 0 actual micros and releases the dirty lease for retry.
    let _fail_http = client::fake().with("api.openai.com/v1/embeddings", client::failed_connection());

    let outcome = embeddings::execute_batch(
        run_id,
        "embedding_index",
        &profile,
        &[DirtyTarget {
            entity_type: EmbeddingEntity::Task.as_str().to_owned(),
            entity_id: task.id,
            snapshot_at: laravel::now().into(),
        }],
    )
    .await?;
    assert_eq!(outcome, BatchOutcome::Failed("network"));

    let run = AiRun::find_or_fail(run_id).await?;
    assert_eq!(run.status, AiRun::STATUS_FAILED);
    assert_eq!(run.actual_micros, 0);
    assert!(embeddings::has_dirty_records().await?);
    drop(_fail_http);

    // Wrong vector dimensions also fail cleanly, release the lease, and write no corrupted vector.
    let queue_fake = queue::fake();
    let PlanOutcome::Dispatched {
        run_id: mismatch_run_id,
        ..
    } = embeddings::plan_dirty_batch().await?
    else {
        panic!("expected retry dirty dispatch");
    };
    drop(queue_fake);

    let _bad_dims = ai::fake_embeddings().reply(vec![vec![0.1_f32; 512]]);
    let mismatch_outcome = embeddings::execute_batch(
        mismatch_run_id,
        "embedding_index",
        &profile,
        &[DirtyTarget {
            entity_type: EmbeddingEntity::Task.as_str().to_owned(),
            entity_id: task.id,
            snapshot_at: laravel::now().into(),
        }],
    )
    .await?;
    assert_eq!(mismatch_outcome, BatchOutcome::Failed("dimension_mismatch"));
    assert_eq!(count_rows("task_embeddings").await?, 0);
    assert!(embeddings::has_dirty_records().await?);

    Ok(())
}

#[laravel::test]
async fn ai_b15_stage3_idempotent_provisioning_works_after_delayed_pgvector_upgrade(
    _app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let conn = db::default_connection()?;

    // Simulate an ADMIN-B56 install whose migrations ran on stock postgres:19 before pgvector existed.
    for sql in [
        "DROP TABLE IF EXISTS task_embeddings",
        "DROP TABLE IF EXISTS note_chunks",
        "DROP TABLE IF EXISTS person_embeddings",
        "DROP TABLE IF EXISTS committee_embeddings",
        "DROP TABLE IF EXISTS committee_decision_embeddings",
        "DROP TABLE IF EXISTS kpi_embeddings",
    ] {
        conn.query(sql).statement().await?;
    }
    conn.query("DROP EXTENSION IF EXISTS vector").statement().await?;
    assert!(!pgvector::embedding_tables_ready_on(&conn).await?);

    // Reconciliation and soft-delete cleanup must succeed cleanly without companion tables.
    let report = embeddings::reconcile_embeddings().await?;
    assert_eq!(report.orphans_deleted, 0);
    embeddings::delete_for(EmbeddingEntity::Task, &[laravel::str::uuid7()]).await?;

    // Once pgvector is enabled on the upgraded server, enabling semantic search idempotently creates all 6 tables.
    pgvector::ensure_enabled_if_available(&conn).await?;
    let _profile = setup_semantic_search(&admin).await?;
    assert!(pgvector::status_on(&conn).await?.enabled);
    assert!(pgvector::embedding_tables_ready_on(&conn).await?);

    Ok(())
}

#[laravel::test]
async fn ai_b15_stage3_stale_write_cas_discards_older_vector_after_mid_flight_edit(
    _app: Application,
) -> laravel::Result<()> {
    let task = Task::factory().titled("Original title before flight").create().await?;
    let captured_hash = sha256_hex(&render_task(&task.title, task.description.as_deref(), None));

    // Simulate a newer edit landing while the provider HTTP call was in flight.
    Task::query()
        .filter(Task::id.eq(task.id))
        .update()
        .title("Newer title saved mid-flight")
        .increment(Task::revision, 1)
        .await?;

    let item = DirtyTarget {
        entity_type: EmbeddingEntity::Task.as_str().to_owned(),
        entity_id: task.id,
        snapshot_at: laravel::now().into(),
    };
    let status = embeddings::persist_single_if_fresh(
        EmbeddingEntity::Task,
        &item,
        "openai|text-embedding-3-small|d1024|symmetric|r1|c1",
        &captured_hash,
        task.revision,
        Vector::from(vec![0.1_f32; 1024]),
    )
    .await?;

    assert_eq!(status, PersistStatus::DiscardedStale);
    let exists: bool = db::query!("SELECT EXISTS(SELECT 1 FROM task_embeddings WHERE task_id = {task.id})")
        .scalar()
        .await?
        .unwrap_or(false);
    assert!(!exists, "stale vector must never overwrite a newer edit");

    Ok(())
}
