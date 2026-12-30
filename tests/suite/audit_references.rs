//! ADMIN-B81: an entry that refers to another record keeps that record's ID beside its name.

use app::http::handlers::{
    audit_entries, committee_decisions, committee_members, kpi_readings, kpi_targets, kpis, note_tasks, notes,
    task_groups, task_promotions, tasks, user_people,
};
use app::models::{
    AuditEntry, Committee, CommitteeDecision, CommitteeMember, Kpi, KpiReading, KpiTarget, Note, Objective, Person,
    Task, User,
};
use laravel::model::create;
use laravel::str::Uuid;
use laravel::testing::prelude::*;

/// What each entry of this action about the record holds, oldest first.
async fn details(subject: Uuid, action: &str) -> laravel::Result<Vec<serde_json::Value>> {
    let entries = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(subject) & AuditEntry::action.eq(action))
        .order_by(AuditEntry::id)
        .get()
        .await?;

    Ok(entries
        .into_iter()
        .map(|entry| entry.details.unwrap_or_default())
        .collect())
}

#[laravel::test]
async fn admin_b81_two_owners_with_one_name_are_told_apart_and_a_rename_loses_nobody(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = Person::factory().named("Ali Hassan").assignable().create().await?;
    let second = Person::factory().named("Ali Hassan").assignable().create().await?;
    let task = Task::factory().owned_by(&first).create().await?;

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "owner_id": second.id}))
        .await
        .assert_redirect();
    Person::query()
        .filter(Person::id.eq(second.id))
        .update()
        .full_name("Ali H. Hassan")
        .await?;
    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "owner_id": null}))
        .await
        .assert_redirect();

    let owners: Vec<_> = details(task.id, "task.owner_changed")
        .await?
        .into_iter()
        .map(|details| details["changes"]["owner"].clone())
        .collect();
    assert_eq!(
        owners,
        [
            json!({"from": "Ali Hassan", "from_id": first.id, "to": "Ali Hassan", "to_id": second.id}),
            json!({"from": "Ali H. Hassan", "from_id": second.id}),
        ]
    );

    Ok(())
}

#[laravel::test]
async fn admin_b81_a_committee_and_an_objective_are_kept_by_id(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let owner = Person::factory().named("Amal").assignable().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;
    let objective = create!(Objective {
        name: "Grow",
        sort_order: 0
    })
    .await?;
    let task = Task::factory().create().await?;
    let note = Note::factory().create().await?;
    let kpi = Kpi::factory().create().await?;

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "committee_id": committee.id}))
        .await
        .assert_redirect();
    app.patch(route!(notes::update, &note)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "committee_id": committee.id}))
        .await
        .assert_redirect();
    app.patch(route!(kpis::update, &kpi)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "objective_id": objective.id, "owner_id": owner.id}))
        .await
        .assert_redirect();

    for (subject, action, field, name, id) in [
        (task.id, "task.committee_changed", "committee", "Audit", committee.id),
        (note.id, "note.committee_changed", "committee", "Audit", committee.id),
        (kpi.id, "kpi.objective_changed", "objective", "Grow", objective.id),
        (kpi.id, "kpi.owner_changed", "owner", "Amal", owner.id),
    ] {
        assert_eq!(
            details(subject, action).await?[0]["changes"][field],
            json!({"to": name, "to_id": id}),
            "{action}"
        );
    }

    Ok(())
}

#[laravel::test]
async fn admin_b81_a_linked_note_is_kept_for_administrators_and_left_out_of_the_tasks_page(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let note = Note::factory().titled("Private talk").create().await?;
    let task = Task::factory().create().await?;

    app.put(route!(note_tasks::update, note.id, task.id)?)
        .acting_as(&admin)
        .await
        .assert_redirect();
    app.delete(route!(note_tasks::destroy, note.id, task.id)?)
        .acting_as(&admin)
        .await
        .assert_redirect();

    assert_eq!(
        details(task.id, "task.note_linked").await?[0]["changes"]["source_note"],
        json!({"to": "Private talk", "to_id": note.id})
    );
    assert_eq!(
        details(task.id, "task.note_unlinked").await?[0]["changes"]["source_note"],
        json!({"from": "Private talk", "from_id": note.id})
    );

    app.get(route!(audit_entries::index)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("entries.0.details.changes.source_note.from_id", note.id.to_string());
    app.get(route!(tasks::index, view = "all", panel = task.id)?)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("detail.activity.0.action", "task.note_unlinked")
        .missing("detail.activity.0.changes");

    Ok(())
}

#[laravel::test]
async fn admin_b81_a_records_page_shows_names_without_ids_and_joins_repeated_edits(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().create().await?;

    for (revision, name) in [(1, "Amal"), (2, "Badr")] {
        let owner = Person::factory().named(name).assignable().create().await?;
        app.patch(route!(tasks::update, &task)?)
            .acting_as(&user)
            .json(json!({"revision": revision, "owner_id": owner.id}))
            .await
            .assert_redirect();
    }

    // Nobody had the task before the two edits, so together they only give it to Badr.
    app.get(route!(tasks::index, view = "all", panel = task.id)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.activity.0.changes", json!({"owner": {"to": "Badr"}}))
        .missing("detail.activity.1");

    Ok(())
}

#[laravel::test]
async fn admin_b81_a_member_and_a_decision_with_its_note_are_named_by_id(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let committee = Committee::factory().create().await?;
    let note = Note::factory()
        .titled("Minutes")
        .of_committee(&committee)
        .create()
        .await?;

    app.post(route!(committee_members::store, &committee)?)
        .acting_as(&user)
        .form([("name", "Noura"), ("role", "chair")])
        .await
        .assert_redirect();
    let member = CommitteeMember::query().first_or_fail().await?;
    app.patch(route!(committee_members::update, &committee, &member)?)
        .acting_as(&user)
        .form([("revision", "1"), ("role", "secretary")])
        .await
        .assert_redirect();
    app.delete(route!(committee_members::destroy, &committee, &member)?)
        .acting_as(&user)
        .await
        .assert_redirect();

    for action in ["member_added", "member_updated", "member_removed"] {
        assert_eq!(
            details(committee.id, &format!("committee.{action}")).await?[0]["about"],
            json!({"member": [{"id": member.id, "name": "Noura"}]}),
            "{action}"
        );
    }

    app.post(route!(committee_decisions::store, &committee)?)
        .acting_as(&user)
        .form([("title", "Approve".to_owned()), ("source_note_id", note.id.to_string())])
        .await
        .assert_redirect();
    let decision = CommitteeDecision::query().first_or_fail().await?;
    app.patch(route!(committee_decisions::update, &committee, &decision)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "source_note_id": null}))
        .await
        .assert_redirect();
    app.delete(route!(committee_decisions::destroy, &committee, &decision)?)
        .acting_as(&user)
        .await
        .assert_redirect();

    let about = json!({"decision": [{"id": decision.id, "name": "Approve"}]});
    let added = &details(committee.id, "committee.decision_added").await?[0];
    let updated = &details(committee.id, "committee.decision_updated").await?[0];
    let removed = &details(committee.id, "committee.decision_removed").await?[0];

    assert_eq!([&added["about"], &updated["about"], &removed["about"]], [&about; 3]);
    assert_eq!(
        added["changes"]["source_note"],
        json!({"to": "Minutes", "to_id": note.id})
    );
    assert_eq!(
        updated["changes"]["source_note"],
        json!({"from": "Minutes", "from_id": note.id})
    );

    Ok(())
}

#[laravel::test]
async fn admin_b81_a_reading_and_a_target_are_named_by_id(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().create().await?;

    app.post(route!(kpi_readings::store, &kpi)?)
        .acting_as(&user)
        .json(json!({"reading_date": "2026-08-01", "value": 12}))
        .await
        .assert_redirect();
    let reading = KpiReading::query().first_or_fail().await?;
    app.patch(route!(kpi_readings::update, &kpi, &reading)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "note": "Checked"}))
        .await
        .assert_redirect();
    app.delete(route!(kpi_readings::destroy, &kpi, &reading)?)
        .acting_as(&user)
        .await
        .assert_redirect();

    for action in ["reading_added", "reading_changed", "reading_removed"] {
        assert_eq!(
            details(kpi.id, &format!("kpi.{action}")).await?[0]["about"],
            json!({"reading": [{"id": reading.id, "name": "2026-08-01"}]}),
            "{action}"
        );
    }

    for value in [json!(100), json!(120), json!(null)] {
        app.put(route!(kpi_targets::update, &kpi)?)
            .acting_as(&user)
            .json(json!({"items": [{"year": 2026, "period": 1, "target_value": value}]}))
            .await
            .assert_redirect();
    }
    let target = KpiTarget::query().first_or_fail().await?;
    let changes = details(kpi.id, "kpi.targets_changed").await?;

    assert_eq!(changes.len(), 3);
    for change in changes {
        assert_eq!(
            change["about"],
            json!({"target": [{"id": target.id, "name": "2026/1"}]})
        );
    }

    Ok(())
}

#[laravel::test]
async fn admin_b81_grouping_and_promoting_name_the_other_tasks(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let task = Task::factory().titled("Call the bank").create().await?;
    let second = Task::factory().titled("Sign").create().await?;

    app.post(route!(task_groups::store)?)
        .acting_as(&user)
        .json(json!({"title": "Lease", "ids": [task.id, second.id]}))
        .await
        .assert_redirect();
    let parent = Task::query().filter(Task::title.eq("Lease")).first_or_fail().await?;
    app.post(route!(task_promotions::store, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 2}))
        .await
        .assert_redirect();

    assert_eq!(
        details(parent.id, "task.grouped").await?[0]["about"],
        json!({"task": [{"id": task.id, "name": "Call the bank"}, {"id": second.id, "name": "Sign"}]})
    );
    assert_eq!(
        details(task.id, "task.promoted").await?[0]["changes"]["parent"],
        json!({"from": "Lease", "from_id": parent.id})
    );

    Ok(())
}

#[laravel::test]
async fn admin_b81_people_a_note_gains_and_loses_are_named_by_id(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let amal = Person::factory().named("Amal").create().await?;
    let badr = Person::factory().named("Badr").create().await?;
    let note = Note::factory().create().await?;

    for (revision, content) in [(1, "With @Amal"), (2, "With @Badr")] {
        app.patch(route!(notes::update, &note)?)
            .acting_as(&user)
            .json(json!({"revision": revision, "content": content}))
            .await
            .assert_redirect();
    }

    let about: Vec<_> = details(note.id, "note.content_changed")
        .await?
        .into_iter()
        .map(|details| details["about"].clone())
        .collect();
    assert_eq!(
        about,
        [
            json!({"people_added": [{"id": amal.id, "name": "Amal"}]}),
            json!({
                "people_added": [{"id": badr.id, "name": "Badr"}],
                "people_removed": [{"id": amal.id, "name": "Amal"}],
            }),
        ]
    );

    Ok(())
}

#[laravel::test]
async fn admin_b81_linking_a_member_keeps_who_they_were_linked_to_before(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    let person = Person::factory().create().await?;

    app.put(route!(user_people::update, member.id)?)
        .acting_as(&admin)
        .form([("person_id", person.id.to_string())])
        .await
        .assert_redirect();
    app.put(route!(user_people::update, member.id)?)
        .acting_as(&admin)
        .await
        .assert_redirect();

    let links = details(member.id, "user.person_linked").await?;
    assert_eq!(links[0]["person_id"], json!(person.id));
    assert_eq!(links[1]["person_id"], json!(null));
    assert_eq!(links[1]["from_person_id"], json!(person.id));

    Ok(())
}
