use app::http::handlers::{
    committee_decisions, committee_members, committee_restorations, committees, search, sessions,
};
use app::models::{
    AuditEntry, Committee, CommitteeDecision, CommitteeMember, CommitteeMemberRole, DecisionStatus, Note, Task,
    TaskStatus, User,
};
use laravel::model::create;
use laravel::testing::prelude::*;

const OP: &str = "0195c1f0-0000-7000-8000-000000000069";

fn committees_url(query: &str) -> laravel::Result<String> {
    Ok(format!("{}?{query}", route!(committees::index)?))
}

async fn audited(committee: &Committee) -> laravel::Result<Vec<String>> {
    let entries = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(committee.id))
        .order_by(AuditEntry::id)
        .get()
        .await?;

    Ok(entries.into_iter().map(|entry| entry.action).collect())
}

#[laravel::test]
async fn comm_b08_a_guest_is_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    let committee = Committee::factory().create().await?;
    let member = create!(CommitteeMember {
        committee_id: committee.id,
        name: "Noura Al-Mansoor".to_owned(),
        role: CommitteeMemberRole::Chair,
    })
    .await?;
    let decision = create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: "RES-2026-01".to_owned(),
        title: "Approve budget".to_owned(),
        decision_date: app::support::tasks::today()?,
        status: DecisionStatus::PendingImplementation,
        search_text: "res-2026-01\napprove budget".to_owned(),
    })
    .await?;

    app.post(route!(committee_members::store, &committee)?)
        .form([("name", "Tariq")])
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.patch(format!("/committees/{}/members/{}", committee.id, member.id))
        .form([("revision", "1"), ("role", "secretary")])
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(format!("/committees/{}/members/{}", committee.id, member.id))
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(committee_decisions::store, &committee)?)
        .form([("title", "Adopt charter")])
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.patch(format!("/committees/{}/decisions/{}", committee.id, decision.id))
        .form([("revision", "1"), ("status", "implemented")])
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(format!("/committees/{}/decisions/{}", committee.id, decision.id))
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(format!("/committees/{}/decisions/{}/tasks", committee.id, decision.id))
        .form([("title", "Execute budget")])
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(
        CommitteeMember::query().filter(CommitteeMember::live()).count().await?,
        1
    );
    assert_eq!(
        CommitteeDecision::query()
            .filter(CommitteeDecision::live())
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn comm_b08_free_text_members_add_update_remove_and_duplicate_check(app: Application) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let committee = Committee::factory().named("Audit Committee").create().await?;

    app.post(route!(committee_members::store, &committee)?)
        .acting_as(&admin)
        .form([("name", " Noura Al-Mansoor "), ("role", "chair")])
        .await
        .assert_redirect();

    // Case-insensitive duplicate on the same committee is refused.
    app.post(route!(committee_members::store, &committee)?)
        .acting_as(&admin)
        .form([("name", "noura al-mansoor"), ("role", "member")])
        .await
        .assert_invalid(&["name"]);

    app.post(route!(committee_members::store, &committee)?)
        .acting_as(&admin)
        .form([("name", "External Advisor"), ("role", "observer")])
        .await
        .assert_redirect();

    let advisor = CommitteeMember::query()
        .filter(CommitteeMember::committee_id.eq(committee.id) & CommitteeMember::name.eq("External Advisor"))
        .first_or_fail()
        .await?;

    // Update role inline.
    app.patch(format!("/committees/{}/members/{}", committee.id, advisor.id))
        .acting_as(&admin)
        .json(json!({ "revision": advisor.revision, "role": "secretary" }))
        .await
        .assert_redirect();

    // Stale revision is refused.
    app.patch(format!("/committees/{}/members/{}", committee.id, advisor.id))
        .acting_as(&admin)
        .json(json!({ "revision": 99, "role": "member" }))
        .await
        .assert_invalid(&["revision"]);

    let response = app
        .get(committees_url(&format!("panel={}", committee.id))?)
        .acting_as(&admin)
        .await;
    let inertia = response.assert_inertia();
    assert_eq!(inertia.prop("committees.data.0.member_count"), Some(&json!(2)));
    assert_eq!(
        inertia.prop("committees.data.0.chair"),
        Some(&json!("Noura Al-Mansoor"))
    );
    assert_eq!(inertia.prop("detail.members.0.name"), Some(&json!("Noura Al-Mansoor")));
    assert_eq!(inertia.prop("detail.members.0.role"), Some(&json!("chair")));
    assert_eq!(inertia.prop("detail.members.1.name"), Some(&json!("External Advisor")));
    assert_eq!(inertia.prop("detail.members.1.role"), Some(&json!("secretary")));

    // Remove and re-add cleanly.
    app.delete(format!("/committees/{}/members/{}", committee.id, advisor.id))
        .acting_as(&admin)
        .await
        .assert_redirect();

    app.post(route!(committee_members::store, &committee)?)
        .acting_as(&admin)
        .form([("name", "External Advisor"), ("role", "member")])
        .await
        .assert_redirect();

    assert_eq!(
        audited(&committee).await?,
        vec![
            "committee.member_added",
            "committee.member_added",
            "committee.member_updated",
            "committee.member_removed",
            "committee.member_added",
        ]
    );

    Ok(())
}

#[laravel::test]
async fn comm_b09_decisions_log_auto_code_tasks_search_and_status(app: Application) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let committee = Committee::factory().named("Investment Committee").create().await?;
    let note = Note::factory().create().await?;
    Note::query()
        .filter(Note::id.eq(note.id))
        .update()
        .committee_id(committee.id)
        .await?;

    let year = app::support::tasks::today()?.year();
    let expected_code_1 = format!("RES-{year}-01");
    let expected_code_2 = format!("RES-{year}-02");

    // Auto-generates RES-YYYY-01 when reference_code is omitted.
    app.post(route!(committee_decisions::store, &committee)?)
        .acting_as(&admin)
        .form([
            ("title", "Approve Q4 CapEx reallocation".to_owned()),
            ("rationale", "Subject to legal review".to_owned()),
            ("source_note_id", note.id.to_string()),
        ])
        .await
        .assert_redirect();

    let first = CommitteeDecision::query()
        .filter(CommitteeDecision::committee_id.eq(committee.id) & CommitteeDecision::live())
        .first_or_fail()
        .await?;
    assert_eq!(first.reference_code, expected_code_1);
    assert_eq!(first.status, DecisionStatus::PendingImplementation);

    // Duplicate reference_code (case-insensitive) is refused.
    app.post(route!(committee_decisions::store, &committee)?)
        .acting_as(&admin)
        .form([
            ("reference_code", expected_code_1.to_lowercase()),
            ("title", "Duplicate code test".to_owned()),
        ])
        .await
        .assert_invalid(&["reference_code"]);

    // Second decision auto-increments to RES-YYYY-02.
    app.post(route!(committee_decisions::store, &committee)?)
        .acting_as(&admin)
        .form([("title", "Endorse cybersecurity charter")])
        .await
        .assert_redirect();

    // Spawn a follow-up task linked to the first decision.
    app.post(format!("/committees/{}/decisions/{}/tasks", committee.id, first.id))
        .acting_as(&admin)
        .form([("title", "Complete legal review")])
        .await
        .assert_redirect();

    let task = Task::query()
        .filter(Task::decision_id.eq(first.id))
        .first_or_fail()
        .await?;
    assert_eq!(task.committee_id, Some(committee.id));

    // Mark task completed and verify progress shows 1/1 in CommitteeDetail.
    Task::query()
        .filter(Task::id.eq(task.id))
        .update()
        .status(TaskStatus::Completed)
        .completed_at(laravel::now())
        .await?;

    let detail_res = app
        .get(committees_url(&format!("panel={}", committee.id))?)
        .acting_as(&admin)
        .await;
    let inertia = detail_res.assert_inertia();
    assert_eq!(
        inertia.prop("detail.next_decision_code"),
        Some(&json!(format!("RES-{year}-03")))
    );
    let decisions = inertia
        .prop("detail.decisions")
        .and_then(|v| v.as_array())
        .expect("decisions array");
    assert_eq!(decisions.len(), 2);
    let first_json = decisions
        .iter()
        .find(|d| d["reference_code"] == json!(expected_code_1))
        .expect("first decision");
    assert_eq!(first_json["tasks_total"], json!(1));
    assert_eq!(first_json["tasks_completed"], json!(1));
    assert_eq!(first_json["source_note"]["id"], json!(note.id));
    assert!(decisions.iter().any(|d| d["reference_code"] == json!(expected_code_2)));

    // Global search finds the decision by reference code or keyword.
    let search_res = app
        .get(format!("{}?q={}", route!(search::index)?, expected_code_1))
        .acting_as(&admin)
        .await;
    let body: serde_json::Value = search_res.json();
    let hits = body["hits"].as_array().expect("hits array");
    assert!(
        hits.iter()
            .any(|hit| hit["title"].as_str().unwrap_or("").contains(&expected_code_1))
    );

    // Update decision status to implemented.
    app.patch(format!("/committees/{}/decisions/{}", committee.id, first.id))
        .acting_as(&admin)
        .json(json!({ "revision": first.revision, "status": "implemented" }))
        .await
        .assert_redirect();

    let updated = CommitteeDecision::find_or_fail(first.id).await?;
    assert_eq!(updated.status, DecisionStatus::Implemented);

    // Delete decision (soft-delete).
    app.delete(format!("/committees/{}/decisions/{}", committee.id, updated.id))
        .acting_as(&admin)
        .await
        .assert_redirect();
    assert!(CommitteeDecision::find_or_fail(updated.id).await?.deleted_at.is_some());

    Ok(())
}

#[laravel::test]
async fn comm_i03_soft_delete_and_restore_committee_preserves_members_and_decisions(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let committee = Committee::factory().named("Risk Committee").create().await?;

    create!(CommitteeMember {
        committee_id: committee.id,
        name: "Kept Chair".to_owned(),
        role: CommitteeMemberRole::Chair,
    })
    .await?;
    create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: "RES-2026-01".to_owned(),
        title: "Keep this decision".to_owned(),
        decision_date: app::support::tasks::today()?,
        status: DecisionStatus::PendingImplementation,
        search_text: "res-2026-01\nkeep this decision".to_owned(),
    })
    .await?;

    app.delete(route!(committees::destroy, &committee)?)
        .acting_as(&admin)
        .form([("revision", "1"), ("op", OP)])
        .await
        .assert_redirect();

    assert_eq!(
        CommitteeMember::query().filter(CommitteeMember::live()).count().await?,
        0
    );
    assert_eq!(
        CommitteeDecision::query()
            .filter(CommitteeDecision::live())
            .count()
            .await?,
        0
    );

    app.post(route!(committee_restorations::store, &committee)?)
        .acting_as(&admin)
        .form([("revision", "2"), ("op", OP)])
        .await
        .assert_redirect();

    assert_eq!(
        CommitteeMember::query().filter(CommitteeMember::live()).count().await?,
        1
    );
    assert_eq!(
        CommitteeDecision::query()
            .filter(CommitteeDecision::live())
            .count()
            .await?,
        1
    );

    Ok(())
}

#[laravel::test]
async fn comm_b08_b09_access_control_enforces_404_on_hidden_and_403_on_visible(
    app: Application,
) -> laravel::Result<()> {
    let scoped = User::factory().scoped().create().await?;
    let hidden = Committee::factory().named("Secret Board").create().await?;
    let owned = Committee::factory().named("Owned Board").create().await?;
    Committee::query()
        .filter(Committee::id.eq(owned.id))
        .update()
        .created_by(scoped.id)
        .await?;

    // Hidden committee returns 404 before validation (ACCESS-I01).
    app.post(route!(committee_members::store, &hidden)?)
        .acting_as(&scoped)
        .form([("name", "")])
        .await
        .assert_not_found();
    app.post(route!(committee_decisions::store, &hidden)?)
        .acting_as(&scoped)
        .form([("title", "")])
        .await
        .assert_not_found();

    // Visible committee is read-only for own-scoped member (403 on write).
    app.post(route!(committee_members::store, &owned)?)
        .acting_as(&scoped)
        .form([("name", "Noura")])
        .await
        .assert_forbidden();
    app.post(route!(committee_decisions::store, &owned)?)
        .acting_as(&scoped)
        .form([("title", "Approve")])
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn comm_b09_private_source_note_is_redacted_cross_committee_note_refused_and_purge_waits_for_tasks(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().create().await?;
    let scoped = User::factory().scoped().create().await?;
    let committee = Committee::factory().named("Board").create().await?;
    let other_committee = Committee::factory().named("Other").create().await?;

    // Give scoped user visibility into `committee` via a task they created.
    Committee::query()
        .filter(Committee::id.eq(committee.id))
        .update()
        .created_by(scoped.id)
        .await?;

    // A private note belonging to `committee` created by admin (hidden from `scoped`).
    let private_note = Note::factory().create().await?;
    Note::query()
        .filter(Note::id.eq(private_note.id))
        .update()
        .committee_id(committee.id)
        .created_by(admin.id)
        .await?;

    // A note belonging to `other_committee` cannot be linked to `committee`'s decision (Finding 4).
    let foreign_note = Note::factory().create().await?;
    Note::query()
        .filter(Note::id.eq(foreign_note.id))
        .update()
        .committee_id(other_committee.id)
        .await?;
    app.post(route!(committee_decisions::store, &committee)?)
        .acting_as(&admin)
        .form([
            ("title", "Cross-committee note".to_owned()),
            ("source_note_id", foreign_note.id.to_string()),
        ])
        .await
        .assert_invalid(&["source_note_id"]);

    // Admin logs a decision linked to the private note.
    app.post(route!(committee_decisions::store, &committee)?)
        .acting_as(&admin)
        .form([
            ("title", "Confidential resolution".to_owned()),
            ("source_note_id", private_note.id.to_string()),
        ])
        .await
        .assert_redirect();

    let decision = CommitteeDecision::query()
        .filter(CommitteeDecision::committee_id.eq(committee.id) & CommitteeDecision::live())
        .first_or_fail()
        .await?;

    // Scoped viewer sees the decision, but source_note is redacted to null (Finding 1).
    let scoped_detail = app
        .get(committees_url(&format!("panel={}", committee.id))?)
        .acting_as(&scoped)
        .await;
    assert_eq!(
        scoped_detail.assert_inertia().prop("detail.decisions.0.source_note"),
        Some(&json!(null))
    );

    // Scoped viewer spawning a follow-up task does NOT inherit the hidden source_note_id (Finding 2).
    app.post(format!("/committees/{}/decisions/{}/tasks", committee.id, decision.id))
        .acting_as(&scoped)
        .form([("title", "Scoped follow-up")])
        .await
        .assert_redirect();

    let task = Task::query()
        .filter(Task::decision_id.eq(decision.id))
        .first_or_fail()
        .await?;
    assert_eq!(task.source_note_id, None);

    // Soft-delete the decision and travel past retention: trash purge must wait while `task` links to it (Finding 3).
    app.delete(format!("/committees/{}/decisions/{}", committee.id, decision.id))
        .acting_as(&admin)
        .await
        .assert_redirect();

    app.travel(laravel::time::ToSpan::days(45));
    app::actions::trash::purge().await?;

    assert!(CommitteeDecision::find(decision.id).await?.is_some());
    assert_eq!(Task::find_or_fail(task.id).await?.decision_id, Some(decision.id));

    Ok(())
}
