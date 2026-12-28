use app::actions::ai_settings::{self, SemanticSearchAction};
use app::actions::proposals::{
    self, CommitInput, CommitItem, CreateNoteProposalPayload, DraftProposal, TaskProposalPayload,
};
use app::actions::search;
use app::actions::settings as settings_actions;
use app::ai::agents::{
    NotePlanMode, NotePlanOutput, NotePlannerAgent, PlannedDecision, PlannedPriority, PlannedTag, PlannedTask,
};
use app::ai::providers;
use app::events::TaskAssigned;
use app::http::handlers::{
    ai_connections, ai_proposal_commits, ai_proposals, ai_settings as admin_ai_handler, note_ai_proposals,
};
use app::models::{
    AccessScope, AiProposal, AiRun, AiSlot, AuditEntry, Committee, CommitteeDecision, CommitteeStatus, Note, Person,
    ProposalKind, ProposalStatus, Task, User,
};
use laravel::ai::{self, Agent, Reply};
use laravel::db::{self, Json, Vector, values};
use laravel::event;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::json;

use crate::search::{approve_refinement, basis_vec, enable_semantic_search};

async fn configure_ai_text(app: &Application, admin: &User) -> laravel::Result<()> {
    let _lists = client::fake();
    app.put(route!(ai_connections::update, "openrouter")?)
        .from("/")
        .acting_as(admin)
        .form([("api_key", "sk-or-note-plan-test")])
        .await
        .assert_redirect_back_without_errors();
    app.put(route!(admin_ai_handler::update, "text_primary")?)
        .from("/")
        .acting_as(admin)
        .form([("provider", "openrouter"), ("model", "anthropic/claude-sonnet-4.6")])
        .await
        .assert_redirect_back_without_errors();
    assert!(
        settings_actions::update(admin, "ai.enabled", &json!(true))
            .await?
            .is_ok()
    );

    Ok(())
}

async fn make_run(actor: &User, note: &Note, generation: i32) -> laravel::Result<AiRun> {
    create!(AiRun {
        actor_id: actor.id,
        capability: "note_plan".to_owned(),
        source_type: AiProposal::SOURCE_NOTE.to_owned(),
        source_id: note.id,
        source_revision: note.revision,
        generation,
        provider: "openrouter".to_owned(),
        model: "anthropic/claude-sonnet-4.6".to_owned(),
        destination_kind: "external".to_owned(),
        destination_label: "openrouter.ai".to_owned(),
        status: AiRun::STATUS_COMPLETED.to_owned(),
        budget_month: "2026-12".to_owned(),
    })
    .await
}

#[laravel::test]
async fn ai_b06_b07_note_proposals_ground_owners_tags_duplicates_decisions_and_reconcile_checkboxes(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;

    let creator = User::factory().create().await?;
    let participant_user = User::factory().scoped().create().await?;
    let stranger = User::factory().scoped().create().await?;

    let sara = Person::factory().named("Sara").assignable().create().await?;
    let _ali = Person::factory().named("Ali Ahmed").assignable().create().await?;
    let ali_hassan = create!(Person::factory().named("Ali Hassan").assignable() {
        user_id: participant_user.id,
    })
    .await?;

    let committee = create!(Committee::factory().named("Finance Committee") {
        created_by: creator.id,
        updated_by: creator.id,
    })
    .await?;

    // Seed an existing workspace tag with canonical casing `Finance`.
    let _other_note = create!(Note::factory().titled("Prior Q3").tagged(&["Finance"]) {
        created_by: creator.id,
        updated_by: creator.id,
    })
    .await?;

    let note_body = "## Meeting\n- [ ] Prepare Q4 slides (@Sara)\n- [ ] Book conference room\n- نقدر نعتمد الميزانية الأسبوع القادم.\n- Discussed audit follow-up with @Ali Hassan.";
    let note = create!(Note::factory().titled("Q4 Finance").written(note_body).of_committee(&committee) {
        created_by: creator.id,
        updated_by: creator.id,
    })
    .await?;
    note.people().sync([sara.id, ali_hassan.id]).await?;

    // Existing linked task on this note to test duplicate detection.
    let _existing_task = create!(Task::factory().titled("Audit follow-up") {
        source_note_id: note.id,
        created_by: creator.id,
        updated_by: creator.id,
    })
    .await?;

    // AI-B06: stranger gets 404; content-only participant (`can_edit: false`) gets 403.
    app.post(route!(note_ai_proposals::store, &note)?)
        .acting_as(&stranger)
        .json(json!({ "revision": note.revision, "mode": "minutes_follow_ups" }))
        .await
        .assert_not_found();

    app.post(route!(note_ai_proposals::store, &note)?)
        .acting_as(&participant_user)
        .json(json!({ "revision": note.revision, "mode": "minutes_follow_ups" }))
        .await
        .assert_status(403);

    // Script bilingual structured output with clear task, ambiguous owner, duplicate, tentative decision, and mixed-case tags.
    let fake = NotePlannerAgent::fake()
        .reply(NotePlanOutput {
            tasks: vec![
                PlannedTask {
                    title: "Prepare Q4 slides".to_owned(),
                    description: None,
                    owner_name: Some("Sara".to_owned()),
                    owner_id: Some(sara.id.to_string()),
                    due_date: Some("2026-12-30".to_owned()),
                    priority: Some(PlannedPriority::High),
                    source_quote: "- [ ] Prepare Q4 slides (@Sara)".to_owned(),
                    date_unclear: false,
                },
                PlannedTask {
                    title: "Audit follow-up".to_owned(),
                    description: None,
                    owner_name: Some("Ali".to_owned()),
                    owner_id: None,
                    due_date: None,
                    priority: None,
                    source_quote: "Discussed audit follow-up".to_owned(),
                    date_unclear: true,
                },
            ],
            decisions: vec![PlannedDecision {
                title: "Approve next year budget".to_owned(),
                rationale: Some("Proposed during discussion".to_owned()),
                decision_date: None,
                source_quote: "نقدر نعتمد الميزانية الأسبوع القادم.".to_owned(),
                tentative: true,
            }],
            tags: vec![
                PlannedTag {
                    name: "finance".to_owned(),
                    source_quote: "Q4 Finance".to_owned(),
                },
                PlannedTag {
                    name: "Q4 Review".to_owned(),
                    source_quote: "Prepare Q4 slides".to_owned(),
                },
            ],
        })
        .prevent_stray_prompts();

    let response = app
        .post(route!(note_ai_proposals::store, &note)?)
        .acting_as(&creator)
        .json(json!({ "revision": note.revision, "mode": "minutes_follow_ups" }))
        .await;
    response.assert_ok();
    fake.assert_prompted_times(1);
    drop(fake);

    let batch: serde_json::Value = response.json();
    let run_id = batch["run_id"].as_str().expect("run_id").to_owned();
    let proposals = batch["proposals"].as_array().expect("proposals array");
    assert_eq!(proposals.len(), 4);

    // 1. Clear task defaults to selected and resolves Sara.
    assert_eq!(proposals[0]["kind"], json!("create_task"));
    assert_eq!(proposals[0]["default_selected"], json!(true));
    assert_eq!(proposals[0]["payload"]["owner_id"], json!(sara.id));

    // 2. Duplicate + ambiguous owner + unclear date starts unselected with all three warnings.
    assert_eq!(proposals[1]["default_selected"], json!(false));
    let warnings_1: Vec<&str> = proposals[1]["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|w| w["code"].as_str())
        .collect();
    assert!(warnings_1.contains(&"possible_duplicate"));
    assert!(warnings_1.contains(&"ambiguous_owner"));
    assert!(warnings_1.contains(&"unclear_date"));

    // 3. Tentative decision is flagged and starts unselected.
    assert_eq!(proposals[2]["kind"], json!("create_committee_decision"));
    assert_eq!(proposals[2]["default_selected"], json!(false));
    assert_eq!(proposals[2]["warnings"][0]["code"], json!("tentative_proposal"));

    // 4. Tags reuse canonical `Finance` casing (`is_existing: true`) and mark `Q4 Review` as new.
    assert_eq!(proposals[3]["kind"], json!("note_tags"));
    assert_eq!(proposals[3]["payload"]["tags"][0]["name"], json!("Finance"));
    assert_eq!(proposals[3]["payload"]["tags"][0]["is_existing"], json!(true));
    assert_eq!(proposals[3]["payload"]["tags"][1]["name"], json!("Q4 Review"));
    assert_eq!(proposals[3]["payload"]["tags"][1]["is_existing"], json!(false));

    // Accept clear task FIRST (reconciling its checkbox and bumping note.revision), then commit tags
    // second without forcing a re-draft — proving remaining cards stay actionable and empty tag selection is refused.
    let clear_task_id = proposals[0]["id"].as_str().unwrap();
    let tags_id = proposals[3]["id"].as_str().unwrap();

    let task_commit = app
        .post(route!(ai_proposal_commits::store)?)
        .acting_as(&creator)
        .json(json!({
            "run_id": run_id,
            "items": [{ "id": clear_task_id }]
        }))
        .await;
    task_commit.assert_ok();
    let task_commit_body: serde_json::Value = task_commit.json();
    let bumped_revision = task_commit_body["note_revisions"][note.id.to_string()]
        .as_i64()
        .expect("bumped note revision returned after checkbox reconciliation");
    assert_eq!(bumped_revision, note.revision + 1);

    // Unselecting every tag chip or redirecting `note_id` to another note is rejected cleanly.
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&creator)
        .json(json!({
            "run_id": run_id,
            "items": [{
                "id": tags_id,
                "source_revision": bumped_revision,
                "payload": {
                    "note_id": note.id,
                    "tags": [{ "name": "Finance", "is_existing": true, "selected": false }],
                    "remaining_slots": 5,
                    "current_tag_count": 0
                }
            }]
        }))
        .await
        .assert_status(422);

    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&creator)
        .json(json!({
            "run_id": run_id,
            "items": [{
                "id": tags_id,
                "source_revision": bumped_revision,
                "payload": {
                    "note_id": _other_note.id,
                    "tags": [{ "name": "Finance", "is_existing": true, "selected": true }],
                    "remaining_slots": 5,
                    "current_tag_count": 0
                }
            }]
        }))
        .await
        .assert_status(422);

    // Committing the remaining tags card succeeds cleanly at the updated revision.
    let tags_commit = app
        .post(route!(ai_proposal_commits::store)?)
        .acting_as(&creator)
        .json(json!({
            "run_id": run_id,
            "items": [{ "id": tags_id, "source_revision": bumped_revision }]
        }))
        .await;
    tags_commit.assert_ok();

    // Task was created and linked to note; tentative decision was NOT created.
    let created_task = Task::query()
        .filter(Task::source_note_id.eq(note.id) & Task::title.eq("Prepare Q4 slides"))
        .first()
        .await?
        .expect("linked task created");
    assert_eq!(created_task.owner_id, Some(sara.id));
    assert_eq!(
        CommitteeDecision::query()
            .filter(CommitteeDecision::committee_id.eq(committee.id))
            .count()
            .await?,
        0
    );

    // Note tags applied + promoted checkbox reconciled to a plain bullet while unrelated checkbox remains (NOTES-B09 + NOTES-B25).
    let refreshed_note = Note::find_or_fail(note.id).await?;
    assert_eq!(
        refreshed_note.tags.0,
        vec!["Finance".to_owned(), "Q4 Review".to_owned()]
    );
    let updated_body = refreshed_note.content.as_deref().unwrap_or_default();
    assert!(updated_body.contains("- Prepare Q4 slides (@Sara)"));
    assert!(!updated_body.contains("- [ ] Prepare Q4 slides"));
    assert!(updated_body.contains("- [ ] Book conference room"));

    // Audit log records `via = "AI"`.
    let audit = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(note.id) & AuditEntry::action.eq("note.tags_changed"))
        .order_by(AuditEntry::id.desc())
        .first()
        .await?
        .expect("tags audit entry");
    assert_eq!(audit.via.as_deref(), Some("AI"));

    Ok(())
}

#[laravel::test]
async fn ai_b08_redraft_preserves_approved_rejects_stale_cross_run_cycles_and_unselected_parents(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;

    let note = create!(Note::factory().titled("Strategy").written("Draft action items") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;

    let run1 = make_run(&admin, &note, 1).await?;
    let batch1 = proposals::persist_generation(
        admin.id,
        run1.id,
        AiProposal::SOURCE_NOTE,
        note.id,
        Some(note.revision),
        1,
        vec![
            DraftProposal {
                kind: ProposalKind::CreateTask,
                depends_on_id: None,
                depends_on_index: None,
                payload: serde_json::to_value(TaskProposalPayload {
                    title: "Approved task from gen 1".to_owned(),
                    description: None,
                    owner_id: None,
                    owner_name: None,
                    due_date: None,
                    priority: None,
                    source_note_id: Some(note.id),
                    committee_id: None,
                    committee_name: None,
                    evidence_timestamp_seconds: None,
                })?,
                source_quote: Some("Draft action items".to_owned()),
                warnings: Vec::new(),
            },
            DraftProposal {
                kind: ProposalKind::CreateTask,
                depends_on_id: None,
                depends_on_index: None,
                payload: serde_json::to_value(TaskProposalPayload {
                    title: "Pending task from gen 1".to_owned(),
                    description: None,
                    owner_id: None,
                    owner_name: None,
                    due_date: None,
                    priority: None,
                    source_note_id: Some(note.id),
                    committee_id: None,
                    committee_name: None,
                    evidence_timestamp_seconds: None,
                })?,
                source_quote: None,
                warnings: Vec::new(),
            },
        ],
    )
    .await?;

    // Approve first proposal in gen 1.
    let approved_id = batch1.proposals[0].id;
    let superseded_id = batch1.proposals[1].id;
    proposals::commit(
        &admin,
        CommitInput {
            run_id: run1.id,
            items: vec![CommitItem {
                id: approved_id,
                payload: None,
                source_revision: None,
            }],
            unlink_orphaned_children: false,
        },
    )
    .await?;

    // Generation 2 re-draft preserves approved gen-1 proposal and supersedes pending gen-1 proposal.
    let run2 = make_run(&admin, &note, 2).await?;
    let batch2 = proposals::persist_generation(
        admin.id,
        run2.id,
        AiProposal::SOURCE_NOTE,
        note.id,
        Some(note.revision),
        2,
        vec![DraftProposal {
            kind: ProposalKind::CreateTask,
            depends_on_id: None,
            depends_on_index: None,
            payload: serde_json::to_value(TaskProposalPayload {
                title: "Gen 2 task".to_owned(),
                description: None,
                owner_id: None,
                owner_name: None,
                due_date: None,
                priority: None,
                source_note_id: Some(note.id),
                committee_id: None,
                committee_name: None,
                evidence_timestamp_seconds: None,
            })?,
            source_quote: None,
            warnings: Vec::new(),
        }],
    )
    .await?;

    assert_eq!(
        AiProposal::find_or_fail(approved_id).await?.status,
        ProposalStatus::Approved
    );
    assert_eq!(
        AiProposal::find_or_fail(superseded_id).await?.status,
        ProposalStatus::Superseded
    );

    // Late completion from older generation (1 < 2) is refused.
    let late_run = make_run(&admin, &note, 1).await?;
    assert!(
        proposals::persist_generation(
            admin.id,
            late_run.id,
            AiProposal::SOURCE_NOTE,
            note.id,
            Some(note.revision),
            1,
            vec![],
        )
        .await
        .is_err()
    );

    // Committing a superseded proposal or cross-run proposal is rejected (422).
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({ "run_id": run1.id, "items": [{ "id": superseded_id }] }))
        .await
        .assert_status(422);

    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({ "run_id": run1.id, "items": [{ "id": batch2.proposals[0].id }] }))
        .await
        .assert_status(422);

    // Parent/child dependency: dismissed parent cannot be silently published; explicit unlink succeeds.
    let dep_run = make_run(&admin, &note, 3).await?;
    let parent_note_proposal = create!(AiProposal {
        run_id: dep_run.id,
        owner_id: admin.id,
        source_type: AiProposal::SOURCE_NOTE.to_owned(),
        source_id: note.id,
        generation: 3,
        kind: ProposalKind::CreateNote,
        status: ProposalStatus::Pending,
        position: 0,
        payload: Json(serde_json::to_value(CreateNoteProposalPayload {
            title: "Voice-created note".to_owned(),
            content: Some("Body".to_owned()),
            note_date: None,
            committee_id: None,
            committee_name: None,
            tags: Vec::new(),
            evidence_timestamp_seconds: None,
        })?),
    })
    .await?;
    let child_task_proposal = create!(AiProposal {
        run_id: dep_run.id,
        owner_id: admin.id,
        source_type: AiProposal::SOURCE_NOTE.to_owned(),
        source_id: note.id,
        generation: 3,
        kind: ProposalKind::CreateTask,
        status: ProposalStatus::Pending,
        position: 1,
        depends_on_id: parent_note_proposal.id,
        payload: Json(serde_json::to_value(TaskProposalPayload {
            title: "Follow up on voice note".to_owned(),
            description: None,
            owner_id: None,
            owner_name: None,
            due_date: None,
            priority: None,
            source_note_id: None,
            committee_id: None,
            committee_name: None,
            evidence_timestamp_seconds: None,
        })?),
    })
    .await?;

    // Dismiss the parent note proposal.
    app.delete(route!(ai_proposals::destroy, &parent_note_proposal)?)
        .acting_as(&admin)
        .await
        .assert_status(204);

    // Selecting only the child without explicit unlink is refused and does NOT publish the dismissed note.
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": dep_run.id,
            "items": [{ "id": child_task_proposal.id }],
            "unlink_orphaned_children": false
        }))
        .await
        .assert_status(422);
    assert_eq!(
        Note::query()
            .filter(Note::title.eq("Voice-created note"))
            .count()
            .await?,
        0
    );

    // Explicitly unlinking creates the standalone task (`source_note_id = None`) while keeping parent dismissed.
    let unlinked = app
        .post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": dep_run.id,
            "items": [{ "id": child_task_proposal.id }],
            "unlink_orphaned_children": true
        }))
        .await;
    unlinked.assert_ok();
    let standalone_task = Task::query()
        .filter(Task::title.eq("Follow up on voice note"))
        .first()
        .await?
        .expect("standalone task created");
    assert_eq!(standalone_task.source_note_id, None);
    assert_eq!(
        AiProposal::find_or_fail(parent_note_proposal.id).await?.status,
        ProposalStatus::Dismissed
    );

    // Cyclic dependencies are rejected cleanly.
    let cycle_run = make_run(&admin, &note, 4).await?;
    let a = create!(AiProposal {
        run_id: cycle_run.id,
        owner_id: admin.id,
        source_type: AiProposal::SOURCE_NOTE.to_owned(),
        source_id: note.id,
        generation: 4,
        kind: ProposalKind::CreateTask,
        status: ProposalStatus::Pending,
        position: 0,
        payload: Json(json!({ "title": "Cycle A" })),
    })
    .await?;
    let b = create!(AiProposal {
        run_id: cycle_run.id,
        owner_id: admin.id,
        source_type: AiProposal::SOURCE_NOTE.to_owned(),
        source_id: note.id,
        generation: 4,
        kind: ProposalKind::CreateTask,
        status: ProposalStatus::Pending,
        position: 1,
        depends_on_id: a.id,
        payload: Json(json!({ "title": "Cycle B" })),
    })
    .await?;
    AiProposal::query()
        .filter(AiProposal::id.eq(a.id))
        .update()
        .depends_on_id(b.id)
        .await?;

    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": cycle_run.id,
            "items": [{ "id": a.id }, { "id": b.id }]
        }))
        .await
        .assert_status(422);

    Ok(())
}

#[laravel::test]
async fn ai_b09_atomic_commit_rollback_idempotent_replay_and_private_proposal_isolation(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;

    let owner = User::factory().scoped().create().await?;
    let sara = Person::factory().named("Sara").assignable().create().await?;
    let note = create!(Note::factory().titled("Owner note").written("Work items") {
        created_by: owner.id,
        updated_by: owner.id,
    })
    .await?;

    let run = make_run(&owner, &note, 1).await?;
    let valid_item = create!(AiProposal {
        run_id: run.id,
        owner_id: owner.id,
        source_type: AiProposal::SOURCE_NOTE.to_owned(),
        source_id: note.id,
        generation: 1,
        kind: ProposalKind::CreateTask,
        status: ProposalStatus::Pending,
        position: 0,
        payload: Json(serde_json::to_value(TaskProposalPayload {
            title: "Atomic task".to_owned(),
            description: None,
            owner_id: Some(sara.id),
            owner_name: Some("Sara".to_owned()),
            due_date: None,
            priority: None,
            source_note_id: Some(note.id),
            committee_id: None,
            committee_name: None,
            evidence_timestamp_seconds: None,
        })?),
    })
    .await?;
    let invalid_item = create!(AiProposal {
        run_id: run.id,
        owner_id: owner.id,
        source_type: AiProposal::SOURCE_NOTE.to_owned(),
        source_id: note.id,
        generation: 1,
        kind: ProposalKind::CreateTask,
        status: ProposalStatus::Pending,
        position: 1,
        payload: Json(serde_json::to_value(TaskProposalPayload {
            title: "   ".to_owned(),
            description: None,
            owner_id: None,
            owner_name: None,
            due_date: None,
            priority: None,
            source_note_id: Some(note.id),
            committee_id: None,
            committee_name: None,
            evidence_timestamp_seconds: None,
        })?),
    })
    .await?;

    // Another user (even a workspace admin) cannot dismiss or commit someone else's private proposal (404).
    app.delete(route!(ai_proposals::destroy, &valid_item)?)
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({ "run_id": run.id, "items": [{ "id": valid_item.id }] }))
        .await
        .assert_not_found();

    // Atomic rollback: invalid second item rolls back the first valid item completely.
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&owner)
        .json(json!({
            "run_id": run.id,
            "items": [{ "id": valid_item.id }, { "id": invalid_item.id }]
        }))
        .await
        .assert_status(422);
    assert_eq!(Task::query().filter(Task::title.eq("Atomic task")).count().await?, 0);
    assert_eq!(
        AiProposal::find_or_fail(valid_item.id).await?.status,
        ProposalStatus::Pending
    );

    // Idempotent replay: committing the same valid proposal twice returns the exact same entity ID and fires one event.
    let events = event::fake();
    let first = app
        .post(route!(ai_proposal_commits::store)?)
        .acting_as(&owner)
        .json(json!({ "run_id": run.id, "items": [{ "id": valid_item.id }] }))
        .await;
    first.assert_ok();
    let first_body: serde_json::Value = first.json();

    let second = app
        .post(route!(ai_proposal_commits::store)?)
        .acting_as(&owner)
        .json(json!({ "run_id": run.id, "items": [{ "id": valid_item.id }] }))
        .await;
    second.assert_ok();
    let second_body: serde_json::Value = second.json();

    assert_eq!(
        first_body["committed"][0]["entity_id"],
        second_body["committed"][0]["entity_id"]
    );
    assert_eq!(Task::query().filter(Task::title.eq("Atomic task")).count().await?, 1);
    events.assert_dispatched_times::<TaskAssigned>(1);

    Ok(())
}

#[laravel::test]
async fn ai_b07_b08_enforces_five_tag_cap_archived_committee_notes_and_parent_before_child_commit(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;

    // 1. Archived committee note (COMM-I03): extracted tasks omit inactive committee_id and commit cleanly.
    let archived_committee = create!(Committee::factory().named("Archived Board") {
        status: CommitteeStatus::Archived,
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let archived_note = create!(Note::factory()
        .titled("Old board minutes")
        .written("Follow up on archive handover")
        .of_committee(&archived_committee)
        .tagged(&["t1", "t2", "t3", "t4", "t5"]) {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;

    let fake = NotePlannerAgent::fake()
        .reply(NotePlanOutput {
            tasks: vec![PlannedTask {
                title: "Complete archive handover".to_owned(),
                description: None,
                owner_name: None,
                owner_id: None,
                due_date: None,
                priority: None,
                source_quote: "Follow up on archive handover".to_owned(),
                date_unclear: false,
            }],
            decisions: vec![],
            tags: vec![PlannedTag {
                name: "extra-tag".to_owned(),
                source_quote: "Old board minutes".to_owned(),
            }],
        })
        .prevent_stray_prompts();

    let drafted = app
        .post(route!(note_ai_proposals::store, &archived_note)?)
        .acting_as(&admin)
        .json(json!({ "revision": archived_note.revision, "mode": "minutes_follow_ups" }))
        .await;
    drafted.assert_ok();
    drop(fake);

    let batch: serde_json::Value = drafted.json();
    let run_id = batch["run_id"].as_str().unwrap();
    let items = batch["proposals"].as_array().unwrap();
    assert_eq!(items.len(), 2);

    // Task has `committee_id: null` and commits cleanly despite archived note committee.
    assert!(items[0]["payload"]["committee_id"].is_null());
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({ "run_id": run_id, "items": [{ "id": items[0]["id"] }] }))
        .await
        .assert_ok();

    // 5-tag note gets `tag_cap_reached` warning (`default_selected: false`) and rejects adding a 6th tag (`NOTES-I03`).
    assert_eq!(items[1]["default_selected"], json!(false));
    assert_eq!(items[1]["warnings"][0]["code"], json!("tag_cap_reached"));
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": run_id,
            "items": [{
                "id": items[1]["id"],
                "source_revision": archived_note.revision,
                "payload": {
                    "note_id": archived_note.id,
                    "tags": [{ "name": "extra-tag", "is_existing": false, "selected": true }],
                    "remaining_slots": 0,
                    "current_tag_count": 5
                }
            }]
        }))
        .await
        .assert_status(422);

    // 2. Parent CreateNote + dependent child CreateTask in the same batch commits parent first and links task.
    let pair_run = make_run(&admin, &archived_note, 2).await?;
    let parent_note = create!(AiProposal {
        run_id: pair_run.id,
        owner_id: admin.id,
        source_type: AiProposal::SOURCE_NOTE.to_owned(),
        source_id: archived_note.id,
        generation: 2,
        kind: ProposalKind::CreateNote,
        status: ProposalStatus::Pending,
        position: 0,
        payload: Json(serde_json::to_value(CreateNoteProposalPayload {
            title: "Parent note from batch".to_owned(),
            content: Some("Created first".to_owned()),
            note_date: None,
            committee_id: None,
            committee_name: None,
            tags: Vec::new(),
            evidence_timestamp_seconds: None,
        })?),
    })
    .await?;
    let child_task = create!(AiProposal {
        run_id: pair_run.id,
        owner_id: admin.id,
        source_type: AiProposal::SOURCE_NOTE.to_owned(),
        source_id: archived_note.id,
        generation: 2,
        kind: ProposalKind::CreateTask,
        status: ProposalStatus::Pending,
        position: 1,
        depends_on_id: parent_note.id,
        payload: Json(serde_json::to_value(TaskProposalPayload {
            title: "Child task linked to new note".to_owned(),
            description: None,
            owner_id: None,
            owner_name: None,
            due_date: None,
            priority: None,
            source_note_id: None,
            committee_id: None,
            committee_name: None,
            evidence_timestamp_seconds: None,
        })?),
    })
    .await?;

    // Pass child BEFORE parent in the request array to prove topological ordering.
    let paired = app
        .post(route!(ai_proposal_commits::store)?)
        .acting_as(&admin)
        .json(json!({
            "run_id": pair_run.id,
            "items": [{ "id": child_task.id }, { "id": parent_note.id }]
        }))
        .await;
    paired.assert_ok();

    let created_note = Note::query()
        .filter(Note::title.eq("Parent note from batch"))
        .first()
        .await?
        .expect("parent note created");
    let created_child = Task::query()
        .filter(Task::title.eq("Child task linked to new note"))
        .first()
        .await?
        .expect("child task created");
    assert_eq!(created_child.source_note_id, Some(created_note.id));

    Ok(())
}

#[laravel::test]
async fn ai_b17_semantic_tools_and_note_proposal_duplicate_warnings_enforce_visibility_and_allow_override(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;
    let profile = enable_semantic_search(&admin).await?;

    let member = create!(User::factory() {
        access_scope: AccessScope::Own,
    })
    .await?;
    let now = laravel::time::Timestamp::from(laravel::now());
    let hash = "d".repeat(64);
    let match_vec = Vector::from(basis_vec(0));

    let committee = create!(Committee::factory().named("Finance Committee") {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    let hidden_committee = create!(Committee::factory().named("Secret Executive Board") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;

    let note = create!(Note::factory().titled("Q4 Planning").written("Review quarterly budget and approve Q4 spending cap.").of_committee(&committee) {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    let related_note = create!(Note::factory().titled("Prior Q3 Budget Notes").written("Quarterly budget baseline and reserve notes.") {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    let hidden_note =
        create!(Note::factory().titled("Confidential Board Budget").written("Private executive budget.") {
            created_by: admin.id,
            updated_by: admin.id,
        })
        .await?;

    let existing_task = create!(Task::factory().titled("مراجعة الميزانية الربعية") {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    let hidden_task = create!(Task::factory().titled("Confidential quarterly budget review") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let trashed_task = create!(Task::factory().titled("Deleted quarterly budget task").trashed() {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    // SEARCH-B05: a live subtask of a trashed task is as hidden as its parent.
    let orphaned_subtask = create!(Task::factory().titled("Quarterly budget subtask").subtask_of(&trashed_task) {
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;

    let existing_decision = create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: "FIN-2026-01",
        title: "اعتماد سقف إنفاق الربع الرابع",
        decision_date: note.note_date,
        search_text: "fin-2026-01\nاعتماد سقف انفاق الربع الرابع",
        created_by: member.id,
        updated_by: member.id,
    })
    .await?;
    let hidden_decision = create!(CommitteeDecision {
        committee_id: hidden_committee.id,
        reference_code: "SEC-2026-01",
        title: "Confidential Q4 spending cap",
        decision_date: note.note_date,
        search_text: "sec-2026-01\nconfidential q4 spending cap",
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;

    db::table("task_embeddings")
        .insert([
            values! {
                task_id: existing_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: existing_task.revision,
                embedded_at: now,
            },
            values! {
                task_id: orphaned_subtask.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: orphaned_subtask.revision,
                embedded_at: now,
            },
            values! {
                task_id: hidden_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: hidden_task.revision,
                embedded_at: now,
            },
            values! {
                task_id: trashed_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: trashed_task.revision,
                embedded_at: now,
            },
        ])
        .await?;
    db::table("note_chunks")
        .insert([
            values! {
                id: laravel::str::uuid7(),
                note_id: note.id,
                chunk_index: 0_i32,
                char_start: 0_i32,
                char_end: 50_i32,
                content_hash: hash.as_str(),
                embedding_profile: profile.as_str(),
                embedding: match_vec.clone(),
                embedded_at: now,
            },
            values! {
                id: laravel::str::uuid7(),
                note_id: related_note.id,
                chunk_index: 0_i32,
                char_start: 0_i32,
                char_end: 50_i32,
                content_hash: hash.as_str(),
                embedding_profile: profile.as_str(),
                embedding: match_vec.clone(),
                embedded_at: now,
            },
            values! {
                id: laravel::str::uuid7(),
                note_id: hidden_note.id,
                chunk_index: 0_i32,
                char_start: 0_i32,
                char_end: 50_i32,
                content_hash: hash.as_str(),
                embedding_profile: profile.as_str(),
                embedding: match_vec.clone(),
                embedded_at: now,
            },
        ])
        .await?;
    db::table("committee_decision_embeddings")
        .insert([
            values! {
                committee_decision_id: existing_decision.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: existing_decision.revision,
                embedded_at: now,
            },
            values! {
                committee_decision_id: hidden_decision.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: hidden_decision.revision,
                embedded_at: now,
            },
        ])
        .await?;

    // NotePlannerAgent exposes semantic tools only when semantic search is active.
    let agent_on = NotePlannerAgent {
        user_id: member.id,
        semantic_search_enabled: true,
        note_search_approval: Some("approved".to_owned()),
        mode: NotePlanMode::ExtractTasksAndDecisions,
        note_id: note.id,
        viewer: member.viewer_scope().await?,
        committee_id: Some(committee.id),
        committee_name: Some(committee.name.clone()),
        allow_decisions: true,
        note_title: note.title.clone(),
        note_date: note.note_date,
        today: note.note_date,
        existing_tags: Vec::new(),
        workspace_tags: Vec::new(),
        existing_task_titles: Vec::new(),
        assignable_people: Vec::new(),
    };
    let tools_on = agent_on.tools();
    assert!(tools_on.find("find_related_tasks").is_some());
    assert!(tools_on.find("find_related_notes").is_some());
    assert!(tools_on.find("find_related_decisions").is_some());

    let agent_off = NotePlannerAgent {
        semantic_search_enabled: false,
        ..agent_on
    };
    let tools_off = agent_off.tools();
    assert!(tools_off.find("find_related_tasks").is_none());
    assert!(tools_off.find("find_related_notes").is_none());
    assert!(tools_off.find("find_related_decisions").is_none());

    // Viewer-scoped retrieval helpers return only visible live records and exclude current note.
    let viewer = member.viewer_scope().await?;
    let embeddings = ai::fake_embeddings()
        .reply([basis_vec(0)])
        .reply([basis_vec(0)])
        .reply([basis_vec(0)])
        .prevent_stray_embeddings();
    let tasks = search::find_related_tasks(&member, viewer, "quarterly budget review", false, false, 5).await?;
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].id, existing_task.id);

    let notes = search::find_related_notes(&member, viewer, "quarterly budget notes", Some(note.id), 5).await?;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].id, related_note.id);

    let decisions = search::find_related_decisions(&member, viewer, "approve q4 spending cap", None, false, 5).await?;
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0].id, existing_decision.id);
    drop(embeddings);

    // Scoped member note planning attaches semantic duplicate warning pointing strictly to visible
    // existing task (never hidden/trashed tasks), unchecks by default, and still allows override.
    let fake_planner = NotePlannerAgent::fake()
        .reply(NotePlanOutput {
            tasks: vec![PlannedTask {
                title: "Review quarterly budget".to_owned(),
                source_quote: "Review quarterly budget".to_owned(),
                ..Default::default()
            }],
            decisions: Vec::new(),
            tags: Vec::new(),
        })
        .prevent_stray_prompts();
    let embeddings = ai::fake_embeddings().reply([basis_vec(0)]).prevent_stray_embeddings();

    let drafted = app
        .post(route!(note_ai_proposals::store, &note)?)
        .acting_as(&member)
        .json(json!({ "revision": note.revision, "mode": "extract_tasks_and_decisions" }))
        .await
        .assert_ok()
        .json();
    drop(fake_planner);
    drop(embeddings);

    let proposals = drafted["proposals"].as_array().expect("proposals");
    assert_eq!(proposals.len(), 1);

    let task_prop = &proposals[0];
    assert_eq!(task_prop["kind"], "create_task");
    assert_eq!(task_prop["default_selected"], false);
    assert_eq!(task_prop["warnings"][0]["code"], "possible_duplicate");
    assert_eq!(task_prop["warnings"][0]["matches"].as_array().unwrap().len(), 1);
    assert_eq!(task_prop["warnings"][0]["matches"][0]["entity_type"], "task");
    assert_eq!(task_prop["warnings"][0]["matches"][0]["id"], json!(existing_task.id));
    assert_eq!(
        task_prop["warnings"][0]["matches"][0]["title"],
        "مراجعة الميزانية الربعية"
    );

    // User can still choose to create the flagged task anyway.
    app.post(route!(ai_proposal_commits::store)?)
        .acting_as(&member)
        .json(json!({
            "run_id": drafted["run_id"],
            "items": [{ "id": task_prop["id"], "source_revision": note.revision }]
        }))
        .await
        .assert_ok();
    assert!(
        Task::query()
            .filter(Task::title.eq("Review quarterly budget"))
            .exists()
            .await?
    );

    // Full-access editor planning a committee note also gets semantic duplicate warnings on decisions.
    let fake_decision_planner = NotePlannerAgent::fake()
        .reply(NotePlanOutput {
            tasks: Vec::new(),
            decisions: vec![PlannedDecision {
                title: "Approve Q4 spending limit".to_owned(),
                source_quote: "approve Q4 spending cap".to_owned(),
                ..Default::default()
            }],
            tags: Vec::new(),
        })
        .prevent_stray_prompts();
    let decision_embeddings = ai::fake_embeddings().reply([basis_vec(0)]).prevent_stray_embeddings();
    let admin_drafted = app
        .post(route!(note_ai_proposals::store, &note)?)
        .acting_as(&admin)
        .json(json!({ "revision": note.revision, "mode": "extract_tasks_and_decisions" }))
        .await
        .assert_ok()
        .json();
    drop(fake_decision_planner);
    drop(decision_embeddings);

    let dec_prop = &admin_drafted["proposals"].as_array().unwrap()[0];
    assert_eq!(dec_prop["kind"], "create_committee_decision");
    assert_eq!(dec_prop["default_selected"], false);
    assert_eq!(dec_prop["warnings"][0]["code"], "possible_duplicate");
    assert_eq!(
        dec_prop["warnings"][0]["matches"][0]["entity_type"],
        "committee_decision"
    );
    assert_eq!(dec_prop["warnings"][0]["matches"][0]["id"], json!(existing_decision.id));
    assert_eq!(
        dec_prop["warnings"][0]["matches"][0]["committee_id"],
        json!(committee.id)
    );

    // Disabling semantic search makes zero outbound embedding calls.
    ai_settings::update_semantic_search(&admin, SemanticSearchAction::Disable)
        .await?
        .expect("disabled");
    let no_embeddings = ai::fake_embeddings().prevent_stray_embeddings();
    assert!(
        search::find_related_tasks(&member, viewer, "new uncached query", false, false, 5)
            .await?
            .is_empty()
    );
    no_embeddings.assert_nothing_generated();

    Ok(())
}

#[laravel::test]
async fn ai_b17_duplicate_warnings_respect_the_cutoff_and_never_keep_a_title(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;
    let profile = enable_semantic_search(&admin).await?;
    let note = create!(Note::factory().titled("Planning").written("Review quarterly budget.") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let existing = create!(Task::factory().titled("Quarterly budget") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    db::table("task_embeddings")
        .insert([values! {
            task_id: existing.id,
            embedding: Vector::from(basis_vec(0)),
            embedding_profile: profile.as_str(),
            content_hash: "d".repeat(64),
            source_revision: existing.revision,
            embedded_at: laravel::time::Timestamp::from(laravel::now()),
        }])
        .await?;

    let draft = async |query: Vec<f32>| {
        let planner = NotePlannerAgent::fake().reply(NotePlanOutput {
            tasks: vec![PlannedTask {
                title: "Review the budget".to_owned(),
                source_quote: "Review quarterly budget".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        });
        let embeddings = ai::fake_embeddings().reply([query]);
        let drafted = app
            .post(route!(note_ai_proposals::store, &note)?)
            .acting_as(&admin)
            .json(json!({ "revision": note.revision, "mode": "extract_tasks_and_decisions" }))
            .await
            .assert_ok()
            .json();
        drop((planner, embeddings));
        Ok::<_, laravel::Error>(drafted["proposals"][0].clone())
    };

    // Cosine similarity 0.5: related enough to find, not close enough to call a duplicate.
    let mut related = basis_vec(0);
    related[0] = 0.5;
    related[1] = 0.75_f32.sqrt();
    assert_eq!(draft(related).await?["default_selected"], true);

    // The same title would be served from the embedding cache, so clear it first.
    laravel::cache::flush().await?;
    let flagged = draft(basis_vec(0)).await?;
    assert_eq!(flagged["warnings"][0]["matches"][0]["title"], "Quarterly budget");

    Task::query().filter(Task::id.eq(existing.id)).delete().await?;
    let shown = app
        .get(route!(note_ai_proposals::index, &note)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert!(!shown.to_string().contains("Quarterly budget\""));
    assert_eq!(shown["proposals"][0]["warnings"][0]["code"], "possible_duplicate");
    Ok(())
}

#[laravel::test]
async fn ai_b17_note_passages_need_the_approval_at_offer_and_at_every_call(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;
    enable_semantic_search(&admin).await?;
    let attempt = providers::resolve_slot(AiSlot::TextPrimary, false)
        .await?
        .expect("text slot");
    assert!(search::note_passage_approval(&attempt).await?.is_none());

    approve_refinement(&admin).await?;
    let attempt = providers::resolve_slot(AiSlot::TextPrimary, false)
        .await?
        .expect("approved text slot");
    let approval = search::note_passage_approval(&attempt).await?;
    assert!(approval.is_some());

    let viewer = admin.viewer_scope().await?;
    // Every agent carries the approval as it was when first granted.
    let agent = || NotePlannerAgent {
        note_search_approval: approval.clone(),
        user_id: admin.id,
        semantic_search_enabled: true,
        mode: NotePlanMode::ExtractTasksAndDecisions,
        note_id: laravel::str::uuid7(),
        viewer,
        committee_id: None,
        committee_name: None,
        allow_decisions: false,
        note_title: "Planning".to_owned(),
        note_date: laravel::time::civil::date(2026, 1, 1),
        today: laravel::time::civil::date(2026, 1, 1),
        existing_tags: Vec::new(),
        workspace_tags: Vec::new(),
        existing_task_titles: Vec::new(),
        assignable_people: Vec::new(),
    };
    let lookup = async |agent: NotePlannerAgent, query: &str| {
        let planner = NotePlannerAgent::fake().script([
            Reply::call("find_related_notes", json!({ "query": query })),
            Reply::output(NotePlanOutput::default()),
        ]);
        agent.prompt("Review the budget.").await?;
        planner.assert_tool_called("find_related_notes");
        Ok::<_, laravel::Error>(())
    };

    let embeddings = ai::fake_embeddings().reply([basis_vec(0)]);
    lookup(agent(), "quarterly budget").await?;
    assert!(!embeddings.recorded().is_empty());
    drop(embeddings);

    ai_settings::approve_search_text(&admin, None)
        .await?
        .expect("withdrawn");
    let embeddings = ai::fake_embeddings().prevent_stray_embeddings();
    lookup(agent(), "annual budget").await?;
    embeddings.assert_nothing_generated();
    Ok(())
}

#[laravel::test]
async fn ai_b17_a_failed_duplicate_check_keeps_the_drafts(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    configure_ai_text(&app, &admin).await?;
    enable_semantic_search(&admin).await?;
    let note = create!(Note::factory().titled("Planning").written("Review quarterly budget.") {
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    // The lookup joins on this column, so every task check now fails.
    db::default_connection()?
        .query("ALTER TABLE task_embeddings RENAME COLUMN task_id TO broken_id")
        .statement()
        .await?;

    let _planner = NotePlannerAgent::fake().reply(NotePlanOutput {
        tasks: vec![PlannedTask {
            title: "Review the budget".to_owned(),
            source_quote: "Review quarterly budget".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let embeddings = ai::fake_embeddings().reply([basis_vec(0)]);
    let drafted = app
        .post(route!(note_ai_proposals::store, &note)?)
        .acting_as(&admin)
        .json(json!({ "revision": note.revision, "mode": "extract_tasks_and_decisions" }))
        .await
        .assert_ok()
        .json();
    assert!(!embeddings.recorded().is_empty());
    assert_eq!(drafted["proposals"][0]["default_selected"], true);
    Ok(())
}
