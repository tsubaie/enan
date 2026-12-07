use app::http::handlers::{
    comments, committees, home, kpi_readings, kpi_targets, kpis, note_bulk_archives, note_bulk_tags, note_exports,
    notes, people, search, task_completions, task_deletions, task_reopenings, tasks, users,
};
use app::models::{AccessScope, Committee, Frequency, Kpi, Note, Person, Task, User};
use laravel::model::create;
use laravel::testing::prelude::*;

const OP: &str = "0195c1f0-0000-7000-8000-000000000011";

#[laravel::test]
async fn own_scoped_member_sees_only_created_or_owned_tasks_and_cannot_edit_or_delete_assigned_tasks(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let member_person = create!(Person::factory() {
        full_name: "Scoped Member",
        user_id: member.id,
        is_assignable: true,
    })
    .await?;

    let secret = create!(Task::factory() {
        title: "Executive secret",
        created_by: admin.id,
    })
    .await?;
    let assigned = create!(Task::factory() {
        title: "Assigned to member",
        created_by: admin.id,
        owner_id: member_person.id,
    })
    .await?;
    let own = create!(Task::factory() {
        title: "Created by member",
        created_by: member.id,
    })
    .await?;

    // List and counts show only the 2 visible tasks (assigned + own).
    app.get(format!("{}?view=all", route!(tasks::index)?))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("tasks.data", 2)
        .equals("counts.all", 2);

    // Probing another user's task returns 404 (not 403).
    app.patch(route!(tasks::update, &secret)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "title": "Hijacked"}))
        .await
        .assert_not_found();
    app.post(route!(task_completions::store, &secret)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_not_found();

    // Assigned task: member CAN complete & reopen, CANNOT edit definition or delete (403).
    app.post(route!(task_completions::store, &assigned)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect();
    app.post(route!(task_reopenings::store, &assigned)?)
        .acting_as(&member)
        .json(json!({"revision": 2}))
        .await
        .assert_redirect();
    app.patch(route!(tasks::update, &assigned)?)
        .acting_as(&member)
        .json(json!({"revision": 3, "title": "Renamed"}))
        .await
        .assert_forbidden();
    app.delete(route!(tasks::destroy, &assigned)?)
        .acting_as(&member)
        .json(json!({"revision": 3, "op": OP}))
        .await
        .assert_forbidden();

    // Assigned task detail marks fields read-only and hides delete; own task is editable.
    app.get(format!("/tasks?panel={}", assigned.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("detail.can_edit", false)
        .equals("detail.can_delete", false);
    app.get(format!("/tasks?panel={}", own.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("detail.can_edit", true)
        .equals("detail.can_delete", true);

    // Own task: member CAN edit and delete.
    app.patch(route!(tasks::update, &own)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "title": "Updated own"}))
        .await
        .assert_redirect();
    app.delete(route!(tasks::destroy, &own)?)
        .acting_as(&member)
        .json(json!({"revision": 2, "op": OP}))
        .await
        .assert_redirect();

    Ok(())
}

#[laravel::test]
async fn own_scoped_member_sees_only_created_or_owned_kpis_and_only_kpi_owner_or_admin_sets_targets(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let owner_user = User::factory().scoped().create().await?;
    let all_member = User::factory().create().await?;
    let owner_person = create!(Person::factory() {
        full_name: "KPI Owner",
        user_id: owner_user.id,
        is_assignable: true,
    })
    .await?;

    let secret = create!(Kpi::factory() {
        name: "Board margin",
        created_by: admin.id,
    })
    .await?;
    let owned = create!(Kpi::factory() {
        name: "Support SLA",
        frequency: Frequency::Quarterly,
        created_by: admin.id,
        owner_id: owner_person.id,
    })
    .await?;

    // Owner sees only their KPI.
    app.get(route!(kpis::index)?)
        .acting_as(&owner_user)
        .await
        .assert_inertia()
        .has_count("kpis.data", 1)
        .equals("counts.all", 1);

    // Another user's KPI is hidden (404).
    app.post(route!(kpi_readings::store, &secret)?)
        .acting_as(&owner_user)
        .json(json!({"reading_date": "2026-08-01", "value": "50"}))
        .await
        .assert_not_found();

    // Assigned KPI owner CAN log readings, CANNOT set targets, edit definition, or delete (403).
    app.post(route!(kpi_readings::store, &owned)?)
        .acting_as(&owner_user)
        .json(json!({"reading_date": "2026-08-01", "value": "95"}))
        .await
        .assert_redirect();
    app.put(route!(kpi_targets::update, &owned)?)
        .acting_as(&owner_user)
        .json(json!({"items": [{"year": 2026, "period": 3, "target_value": "98"}]}))
        .await
        .assert_forbidden();
    app.patch(route!(kpis::update, &owned)?)
        .acting_as(&owner_user)
        .json(json!({"revision": 1, "name": "Hijacked"}))
        .await
        .assert_forbidden();
    app.delete(route!(kpis::destroy, &owned)?)
        .acting_as(&owner_user)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_forbidden();

    // Assigned KPI detail marks definition and targets read-only and hides delete.
    app.get(format!("/kpis?panel={}", owned.id))
        .acting_as(&owner_user)
        .await
        .assert_inertia()
        .equals("detail.can_edit", false)
        .equals("detail.can_delete", false)
        .equals("detail.can_set_targets", false);

    // Non-owner member (even with `all` scope) CANNOT set targets on someone else's owned KPI.
    app.get(format!("/kpis?panel={}", owned.id))
        .acting_as(&all_member)
        .await
        .assert_inertia()
        .equals("detail.can_set_targets", false);
    app.put(route!(kpi_targets::update, &owned)?)
        .acting_as(&all_member)
        .json(json!({"items": [{"year": 2026, "period": 3, "target_value": "10"}]}))
        .await
        .assert_forbidden();

    // Admin CAN set targets on any KPI.
    app.put(route!(kpi_targets::update, &owned)?)
        .acting_as(&admin)
        .json(json!({"items": [{"year": 2026, "period": 3, "target_value": "99"}]}))
        .await
        .assert_redirect();

    // Member creating their own KPI auto-owns it and can set targets & edit it.
    app.post(route!(kpis::store)?)
        .acting_as(&owner_user)
        .form([("name", "My Personal KPI")])
        .await
        .assert_redirect();
    let mine = Kpi::query()
        .filter(Kpi::name.eq("My Personal KPI"))
        .first_or_fail()
        .await?;
    assert_eq!(mine.owner_id, Some(owner_person.id));
    app.put(route!(kpi_targets::update, &mine)?)
        .acting_as(&owner_user)
        .json(json!({"items": [{"year": 2026, "period": 3, "target_value": "50"}]}))
        .await
        .assert_redirect();

    Ok(())
}

#[laravel::test]
async fn own_scoped_member_sees_only_created_or_participating_notes_and_cannot_export_or_delete_others(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let member_person = create!(Person::factory() {
        full_name: "Noura",
        user_id: member.id,
    })
    .await?;

    let secret = create!(Note::factory() {
        title: "Board confidential",
        created_by: admin.id,
    })
    .await?;
    let shared = create!(Note::factory() {
        title: "Shared with Noura",
        created_by: admin.id,
    })
    .await?;
    shared.people().sync([member_person.id]).await?;

    app.get(route!(notes::index)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("notes.data", 1)
        .equals("counts.all", 1);

    // Direct export and update on hidden note return 404.
    app.get(route!(note_exports::show, secret.id, "docx")?)
        .acting_as(&member)
        .await
        .assert_not_found();
    app.patch(route!(notes::update, &secret)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "title": "Nope"}))
        .await
        .assert_not_found();

    // Participant CAN export & edit content only, CANNOT edit metadata (title/tags/etc.) or delete (403).
    app.get(format!("/notes?panel={}", shared.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("detail.can_edit", false)
        .equals("detail.can_delete", false);
    app.get(route!(note_exports::show, shared.id, "docx")?)
        .acting_as(&member)
        .await
        .assert_ok();
    app.patch(route!(notes::update, &shared)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "content": "Updated body by @Noura"}))
        .await
        .assert_redirect();
    app.patch(route!(notes::update, &shared)?)
        .acting_as(&member)
        .json(json!({"revision": 2, "title": "Hijacked title"}))
        .await
        .assert_forbidden();
    app.delete(route!(notes::destroy, &shared)?)
        .acting_as(&member)
        .json(json!({"revision": 2, "op": OP}))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn own_scoped_member_has_read_only_directory_and_no_leaks_in_search_home_or_person_detail(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let colleague = Person::factory().named("Colleague").create().await?;
    let committee = Committee::factory().named("Audit Committee").create().await?;

    let secret_task = create!(Task::factory() {
        title: "TopSecretTaskAlpha",
        created_by: admin.id,
        owner_id: colleague.id,
        committee_id: committee.id,
    })
    .await?;
    let secret_note = create!(Note::factory() {
        title: "TopSecretNoteAlpha",
        created_by: admin.id,
        committee_id: committee.id,
    })
    .await?;
    secret_note.people().sync([colleague.id]).await?;
    create!(Kpi::factory() {
        name: "TopSecretKpiAlpha",
        created_by: admin.id,
    })
    .await?;

    // Directory is readable, but create/update/delete are 403.
    app.get(route!(people::index)?).acting_as(&member).await.assert_ok();
    app.post(route!(people::store)?)
        .acting_as(&member)
        .form([("full_name", "Unauthorized")])
        .await
        .assert_forbidden();
    app.post(route!(committees::store)?)
        .acting_as(&member)
        .form([("name", "Unauthorized")])
        .await
        .assert_forbidden();

    // Colleague's PersonDetail hides tasks and notes the member cannot see.
    app.get(format!("{}?panel={}", route!(people::index)?, colleague.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("detail.tasks", 0)
        .has_count("detail.recent_notes", 0);

    // Other people's committees are hidden from list, counts, detail, and search.
    app.get(route!(committees::index)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("committees.data", 0)
        .equals("counts.all", 0);
    app.get(format!("{}?panel={}", route!(committees::index)?, committee.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("detail", serde_json::Value::Null);

    let committee_search = app
        .get(format!("{}?q=Audit", route!(search::index)?))
        .acting_as(&member)
        .await;
    committee_search.assert_ok();
    assert_eq!(committee_search.json()["hits"].as_array().unwrap().len(), 0);

    // Global search returns zero hits for hidden items.
    let found = app
        .get(format!("{}?q=TopSecret", route!(search::index)?))
        .acting_as(&member)
        .await;
    found.assert_ok();
    assert_eq!(found.json()["hits"].as_array().unwrap().len(), 0);

    // Home dashboard & sidebar nav.tasks count zero hidden tasks.
    app.get(route!(home::show)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("nav.tasks", 0)
        .equals("home.overdue.count", 0)
        .equals("home.today.count", 0);

    // Commenting on a hidden task returns 404.
    app.post(route!(comments::store)?)
        .acting_as(&member)
        .json(json!({"entity_type": "task", "entity_id": secret_task.id, "body": "Hi"}))
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn new_members_default_to_own_scope_and_admins_can_grant_all_scope(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    create!(Task::factory() {
        title: "Admin task",
        created_by: admin.id,
    })
    .await?;

    app.post(route!(users::store)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("name", "Fresh Member"),
            ("email", "fresh@office.sa"),
            ("role", "member"),
        ])
        .await
        .assert_redirect_back_without_errors();

    let fresh = User::query()
        .filter(User::email.eq("fresh@office.sa"))
        .first_or_fail()
        .await?;
    assert_eq!(fresh.access_scope, AccessScope::Own);

    app.get(format!("{}?view=all", route!(tasks::index)?))
        .acting_as(&fresh)
        .await
        .assert_inertia()
        .has_count("tasks.data", 0);

    // Admin upgrades the member's access_scope to `all`.
    app.patch(route!(users::update, fresh.id)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("revision", "1"),
            ("name", "Fresh Member"),
            ("role", "member"),
            ("access_scope", "all"),
            ("is_active", "true"),
        ])
        .await
        .assert_redirect_back_without_errors();

    let upgraded = User::find_or_fail(fresh.id).await?;
    assert_eq!(upgraded.access_scope, AccessScope::All);

    app.get(format!("{}?view=all", route!(tasks::index)?))
        .acting_as(&upgraded)
        .await
        .assert_inertia()
        .has_count("tasks.data", 1);

    Ok(())
}

#[laravel::test]
async fn own_scoped_member_sees_parent_task_when_assigned_a_subtask(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let member_person = create!(Person::factory() {
        full_name: "Subtask Assignee",
        user_id: member.id,
        is_assignable: true,
    })
    .await?;
    let other_person = create!(Person::factory() {
        full_name: "Colleague",
        is_assignable: true,
    })
    .await?;

    let parent = create!(Task::factory() {
        title: "Board Pack",
        description: "Confidential executive context",
        priority: app::models::TaskPriority::Urgent,
        due_date: laravel::time::civil::date(2020, 1, 1),
        owner_id: other_person.id,
        created_by: admin.id,
    })
    .await?;
    let own_subtask = create!(Task::factory() {
        title: "Prepare slide 3",
        parent_id: parent.id,
        created_by: admin.id,
        owner_id: member_person.id,
    })
    .await?;
    create!(Task::factory() {
        title: "Confidential financial annex",
        parent_id: parent.id,
        sort_order: 1,
        created_by: admin.id,
        owner_id: other_person.id,
    })
    .await?;

    // Parent shows title only (all metadata redacted) and ONLY the member's own subtask.
    // Overdue / Today / Next counts exclude the `subtask_only` parent so its due date & status never leak.
    app.get(format!("{}?view=all&panel={}", route!(tasks::index)?, parent.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("tasks.data", 1)
        .equals("counts.all", 1)
        .equals("counts.overdue", 0)
        .equals("counts.today", 0)
        .equals("counts.next", 0)
        .equals("tasks.data.0.title", "Board Pack")
        .equals("tasks.data.0.subtask_only", true)
        .equals("tasks.data.0.description", serde_json::Value::Null)
        .equals("tasks.data.0.priority", serde_json::Value::Null)
        .equals("tasks.data.0.owner", serde_json::Value::Null)
        .equals("detail.id", parent.id.to_string())
        .equals("detail.subtask_only", true)
        .equals("detail.description", serde_json::Value::Null)
        .equals("detail.priority", serde_json::Value::Null)
        .equals("detail.due_date", serde_json::Value::Null)
        .equals("detail.owner", serde_json::Value::Null)
        .equals("detail.can_comment", false)
        .has_count("detail.subtasks", 1)
        .equals("detail.subtasks.0.title", "Prepare slide 3");

    // Cannot complete the parent task itself (403), but CAN complete their own subtask.
    app.post(route!(task_completions::store, &parent)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_forbidden();
    app.post(route!(task_completions::store, &own_subtask)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect();

    // Parent description & metadata must not leak in global search or the parent owner's Person detail.
    let desc_search = app
        .get(format!("{}?q=Secret", route!(search::index)?))
        .acting_as(&member)
        .await;
    desc_search.assert_ok();
    assert_eq!(desc_search.json()["hits"].as_array().unwrap().len(), 0);
    app.get(format!("{}?panel={}", route!(people::index)?, other_person.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("detail.tasks", 0);

    Ok(())
}

#[laravel::test]
async fn bulk_actions_and_linked_views_enforce_ownership_boundaries(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let member_person = create!(Person::factory() {
        full_name: "Sara",
        user_id: member.id,
        is_assignable: true,
    })
    .await?;
    let committee = Committee::factory().named("Shared Committee").create().await?;

    // 1. Bulk task delete must never trash subtasks under another user's parent task.
    let my_task = create!(Task::factory() {
        title: "My task",
        created_by: member.id,
        committee_id: committee.id,
    })
    .await?;
    let admin_parent = create!(Task::factory() {
        title: "Admin parent",
        created_by: admin.id,
        committee_id: committee.id,
    })
    .await?;
    let admin_subtask = create!(Task::factory() {
        title: "Admin subtask",
        parent_id: admin_parent.id,
        created_by: admin.id,
    })
    .await?;

    app.post(route!(task_deletions::store)?)
        .acting_as(&member)
        .json(json!({"op": OP, "ids": [my_task.id, admin_parent.id]}))
        .await
        .assert_redirect();
    assert!(Task::find(my_task.id).await?.unwrap().deleted_at.is_some());
    assert!(Task::find(admin_parent.id).await?.unwrap().deleted_at.is_none());
    assert!(Task::find(admin_subtask.id).await?.unwrap().deleted_at.is_none());

    // 2. Bulk archive & bulk tag must ignore shared notes where the member is only a participant.
    let secret_note = create!(Note::factory() {
        title: "Private Board Note",
        created_by: admin.id,
        committee_id: committee.id,
        tags: laravel::db::Json(vec!["confidential-tag".to_owned()]),
    })
    .await?;
    let shared_note = create!(Note::factory() {
        title: "Shared with Sara",
        created_by: admin.id,
        committee_id: committee.id,
    })
    .await?;
    shared_note.people().sync([member_person.id]).await?;

    app.post(route!(note_bulk_archives::store)?)
        .acting_as(&member)
        .json(json!({"ids": [shared_note.id]}))
        .await
        .assert_redirect();
    assert!(Note::find(shared_note.id).await?.unwrap().archived_at.is_none());

    app.post(route!(note_bulk_tags::store)?)
        .acting_as(&member)
        .json(json!({"ids": [shared_note.id], "tag": "hijacked"}))
        .await
        .assert_redirect();
    assert!(Note::find(shared_note.id).await?.unwrap().tags.0.is_empty());

    // 3. Notes tags, attachable_tasks, and shared note's linked tasks must hide other users' records.
    create!(Task::factory() {
        title: "Secret task on shared note",
        created_by: admin.id,
        source_note_id: shared_note.id,
    })
    .await?;
    app.get(format!("{}?panel={}", route!(notes::index)?, shared_note.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("tags", 0)
        .has_count("detail.tasks", 0)
        .reload_only(&["attachable_tasks"])
        .await
        .has_count("attachable_tasks", 0);

    // 4. Assigned task hides source_note when the member cannot view that note.
    let task_from_secret = create!(Task::factory() {
        title: "Follow-up from board",
        created_by: admin.id,
        owner_id: member_person.id,
        source_note_id: secret_note.id,
    })
    .await?;
    app.get(format!("{}?panel={}", route!(tasks::index)?, task_from_secret.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("detail.source_note", serde_json::Value::Null);

    // 5. Shared committee detail linked_activity excludes hidden tasks and notes.
    let resp = app
        .get(format!("{}?panel={}", route!(committees::index)?, committee.id))
        .acting_as(&member)
        .await;
    let activity = resp
        .assert_inertia()
        .prop("detail.linked_activity")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    assert!(!activity.iter().any(|entry| entry["id"] == admin_parent.id.to_string()));
    assert!(!activity.iter().any(|entry| entry["id"] == secret_note.id.to_string()));

    // 6. Cannot link a new task or note to a hidden committee, nor a task to a hidden/shared note.
    let hidden_committee = Committee::factory().named("Executive Only").create().await?;
    app.post(route!(tasks::store)?)
        .acting_as(&member)
        .json(json!({"title": "Probe", "committee_id": hidden_committee.id}))
        .await
        .assert_not_found();
    app.post(route!(notes::store)?)
        .acting_as(&member)
        .json(json!({"title": "Probe", "committee_id": hidden_committee.id}))
        .await
        .assert_not_found();
    app.post(route!(tasks::store)?)
        .acting_as(&member)
        .json(json!({"title": "Probe", "source_note_id": secret_note.id}))
        .await
        .assert_not_found();
    app.post(route!(tasks::store)?)
        .acting_as(&member)
        .json(json!({"title": "Probe", "source_note_id": shared_note.id}))
        .await
        .assert_forbidden();

    Ok(())
}
