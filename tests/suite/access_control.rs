use app::http::handlers::{
    account, comment_likes, comment_pins, comments, committee_orders, committee_restorations, committee_tasks,
    committees, exports, home, jobs, kpi_orders, kpi_readings, kpi_restorations, kpi_targets, kpis, mcp, note_archives,
    note_bulk_archives, note_bulk_tags, note_checklist_items, note_deletions, note_exports, note_restorations,
    note_tasks, notes, people, person_deletions, person_restorations, person_users, recent_searches, search, sessions,
    settings as admin_settings, task_closures, task_completions, task_deletions, task_groups, task_promotions,
    task_reopenings, task_restorations, task_snoozes, task_subtask_orders, tasks, updates, user_people, users,
};
use app::models::{
    AccessScope, Comment, Committee, CommitteeDecision, DecisionStatus, Frequency, Kpi, Note, Person, Role, Task,
    TaskPriority, TaskStatus, User,
};
use laravel::model::{create, update};
use laravel::testing::prelude::*;

const OP: &str = "0195c1f0-0000-7000-8000-000000000011";
const OP2: &str = "0195c1f0-0000-7000-8000-000000000022";

#[laravel::test]
async fn access_i02_b01_b12_new_members_default_to_own_scope_and_admins_can_grant_all_scope(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    create!(Task::factory() {
        title: "Admin task",
        created_by: admin.id,
    })
    .await?;

    // Creating a member via /admin/users defaults to `own` scope.
    app.post(route!(users::store)?)
        .from("/")
        .acting_as(&admin)
        .form([
            ("name", "Fresh Member"),
            ("email", "fresh@office.sa"),
            ("role", "member"),
            ("directory", "create"),
        ])
        .await
        .assert_redirect();

    let fresh = User::query()
        .filter(User::email.eq("fresh@office.sa"))
        .first_or_fail()
        .await?;
    assert_eq!(fresh.access_scope, AccessScope::Own);
    assert!(Person::query().filter(Person::user_id.eq(fresh.id)).exists().await?);

    // Regular member cannot access /admin/users or self-escalate via /account.
    app.get(route!(users::index)?)
        .acting_as(&fresh)
        .await
        .assert_forbidden();
    app.patch(route!(users::update, &fresh)?)
        .acting_as(&fresh)
        .json(
            json!({"revision": 1, "name": "Fresh Member", "role": "member", "is_active": true, "access_scope": "all"}),
        )
        .await
        .assert_forbidden();
    app.patch(route!(account::update)?)
        .acting_as(&fresh)
        .json(json!({"revision": 1, "name": "Fresh Member", "access_scope": "all"}))
        .await
        .assert_redirect();
    assert_eq!(User::find(fresh.id).await?.unwrap().access_scope, AccessScope::Own);

    // Granting workspace access from PersonDetail also defaults to `own` scope.
    let directory_person = Person::factory().named("Granted Person").create().await?;
    app.post(route!(person_users::store, &directory_person)?)
        .acting_as(&admin)
        .json(json!({"email": "granted@office.sa", "role": "member"}))
        .await
        .assert_redirect();
    let granted = User::query()
        .filter(User::email.eq("granted@office.sa"))
        .first_or_fail()
        .await?;
    assert_eq!(granted.access_scope, AccessScope::Own);

    // Fresh `own`-scoped member sees 0 admin tasks.
    app.get(route!(tasks::index)?)
        .acting_as(&fresh)
        .await
        .assert_inertia()
        .equals("counts.all", 0);

    // Admin grants `all` scope; member now sees workspace tasks (ACCESS-B12), still no /admin.
    app.patch(route!(users::update, &fresh)?)
        .acting_as(&admin)
        .json(json!({
            "revision": 2,
            "name": "Fresh Member",
            "role": "member",
            "is_active": true,
            "access_scope": "all"
        }))
        .await
        .assert_redirect();

    let promoted = User::find(fresh.id).await?.unwrap();
    assert_eq!(promoted.access_scope, AccessScope::All);
    app.get(route!(tasks::index)?)
        .acting_as(&promoted)
        .await
        .assert_inertia()
        .equals("counts.all", 1);
    app.get(route!(users::index)?)
        .acting_as(&promoted)
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn access_i08_member_without_linked_person_sees_only_created_items_without_errors(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let unlinked = User::factory().scoped().create().await?;
    let other_person = Person::factory().named("Colleague").create().await?;
    let admin_committee = Committee::factory().named("Admin Committee").create().await?;

    create!(Task::factory() {
        title: "Admin task",
        due_date: laravel::time::today().saturating_sub(laravel::time::ToSpan::days(2)),
        created_by: admin.id,
        owner_id: other_person.id,
        committee_id: admin_committee.id,
    })
    .await?;
    create!(Task::factory() {
        title: "Unlinked member task",
        due_date: laravel::time::today().saturating_sub(laravel::time::ToSpan::days(2)),
        created_by: unlinked.id,
    })
    .await?;
    create!(Kpi::factory() {
        name: "Admin KPI",
        created_by: admin.id,
        owner_id: other_person.id,
    })
    .await?;
    create!(Kpi::factory() {
        name: "Unlinked member KPI",
        created_by: unlinked.id,
    })
    .await?;
    create!(Note::factory() {
        title: "Admin note",
        created_by: admin.id,
        committee_id: admin_committee.id,
    })
    .await?;
    create!(Note::factory() {
        title: "Unlinked member note",
        created_by: unlinked.id,
    })
    .await?;

    // Every module loads cleanly with person_id = None and shows only created items.
    app.get(route!(home::show)?)
        .acting_as(&unlinked)
        .await
        .assert_inertia()
        .equals("nav.overdue", 1);
    app.get(route!(tasks::index)?)
        .acting_as(&unlinked)
        .await
        .assert_inertia()
        .equals("counts.all", 1);
    app.get(route!(kpis::index)?)
        .acting_as(&unlinked)
        .await
        .assert_inertia()
        .equals("counts.all", 1);
    app.get(route!(notes::index)?)
        .acting_as(&unlinked)
        .await
        .assert_inertia()
        .equals("counts.all", 1);
    app.get(route!(committees::index)?)
        .acting_as(&unlinked)
        .await
        .assert_inertia()
        .equals("counts.all", 0);
    app.get(route!(people::index)?).acting_as(&unlinked).await.assert_ok();

    let found = app
        .get(format!("{}?q=Admin", route!(search::index)?))
        .acting_as(&unlinked)
        .await;
    found.assert_ok();
    assert_eq!(found.json()["hits"].as_array().unwrap().len(), 0);

    Ok(())
}

#[laravel::test]
async fn access_b07_committee_order_uses_only_visible_open_tasks(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let first = Committee::factory().named("Alpha").create().await?;
    let second = Committee::factory().named("Beta").create().await?;

    for committee in [&first, &second] {
        create!(Task::factory() { created_by: member.id, committee_id: committee.id }).await?;
    }
    create!(Task::factory() { created_by: admin.id, committee_id: second.id }).await?;

    let url = format!("{}?sort=open_tasks", route!(committees::index)?);
    app.get(url.clone())
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("committees.data.0.name", "Alpha")
        .equals("committees.data.1.stats.open", 1);
    app.get(url)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("committees.data.0.name", "Beta")
        .equals("committees.data.0.stats.open", 2);

    Ok(())
}

#[laravel::test]
async fn access_b07_decision_task_counts_include_only_visible_tasks(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;
    let decision = create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: "RES-2026-01".to_owned(),
        title: "Appoint an auditor".to_owned(),
        decision_date: app::support::tasks::today()?,
        status: DecisionStatus::PendingImplementation,
        search_text: "res-2026-01\nappoint an auditor".to_owned(),
    })
    .await?;
    create!(Task::factory().completed() {
        created_by: member.id,
        committee_id: committee.id,
        decision_id: decision.id,
    })
    .await?;
    create!(Task::factory() {
        created_by: admin.id,
        committee_id: committee.id,
        decision_id: decision.id,
    })
    .await?;

    let url = format!("{}?panel={}", route!(committees::index)?, committee.id);
    app.get(url.clone())
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("detail.decisions.0.tasks_total", 1)
        .equals("detail.decisions.0.tasks_completed", 1);
    app.get(url)
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("detail.decisions.0.tasks_total", 2)
        .equals("detail.decisions.0.tasks_completed", 1);

    Ok(())
}

#[laravel::test]
async fn access_i03_b04_task_and_note_rows_hide_private_links_and_counts(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let committee = Committee::factory().named("Planning").create().await?;
    let private = create!(Note::factory() { created_by: admin.id }).await?;
    let visible = create!(Note::factory() {
        created_by: member.id,
        committee_id: committee.id,
    })
    .await?;
    create!(Task::factory() {
        created_by: member.id,
        committee_id: committee.id,
        source_note_id: private.id,
    })
    .await?;
    create!(Task::factory() {
        created_by: admin.id,
        source_note_id: visible.id,
    })
    .await?;

    app.get(format!("{}?view=all", route!(tasks::index)?))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("tasks.data", 1)
        .equals("tasks.data.0.source_note", serde_json::Value::Null);
    app.get(format!("{}?panel={}", route!(notes::index)?, visible.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("notes.data.0.open_tasks", 0)
        .equals("notes.data.0.done_tasks", 0)
        .equals("detail.open_tasks", 0)
        .equals("detail.done_tasks", 0)
        .has_count("detail.tasks", 0);
    app.get(format!("{}?panel={}", route!(committees::index)?, committee.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("detail.tasks", 1)
        .equals("detail.tasks.0.source_note", serde_json::Value::Null)
        .equals("detail.notes.0.open_tasks", 0)
        .equals("detail.notes.0.done_tasks", 0);

    app.get(format!("{}?panel={}", route!(committees::index)?, committee.id))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("detail.tasks.0.source_note.id", private.id.to_string())
        .equals("detail.notes.0.open_tasks", 1);

    Ok(())
}

#[laravel::test]
async fn access_i01_b02_b04_tasks_enforce_created_assigned_hidden_and_source_note_redaction(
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

    let private_note = create!(Note::factory() {
        title: "Private Board Minutes",
        created_by: admin.id,
    })
    .await?;
    let shared_note = create!(Note::factory() {
        title: "Team Sync",
        created_by: admin.id,
    })
    .await?;
    shared_note.people().sync([member_person.id]).await?;

    let secret = create!(Task::factory() {
        title: "Executive secret",
        created_by: admin.id,
    })
    .await?;
    let secret_subtask = create!(Task::factory() {
        title: "Secret child",
        parent_id: secret.id,
        created_by: admin.id,
    })
    .await?;
    let assigned_private_source = create!(Task::factory() {
        title: "Assigned from private note",
        created_by: admin.id,
        owner_id: member_person.id,
        source_note_id: private_note.id,
    })
    .await?;
    let assigned_shared_source = create!(Task::factory() {
        title: "Assigned from shared note",
        created_by: admin.id,
        owner_id: member_person.id,
        source_note_id: shared_note.id,
    })
    .await?;
    let own = create!(Task::factory() {
        title: "Created by member",
        created_by: member.id,
    })
    .await?;

    // List & counts include only created + assigned (3 tasks, never `secret`).
    app.get(format!("{}?view=all", route!(tasks::index)?))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("tasks.data", 3)
        .equals("counts.all", 3);

    // Hidden task returns 404 on EVERY action (ACCESS-I01).
    app.patch(route!(tasks::update, &secret)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "title": "Hijacked"}))
        .await
        .assert_not_found();
    app.delete(route!(tasks::destroy, &secret)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_not_found();
    app.post(route!(task_completions::store, &secret)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_not_found();
    app.post(route!(task_reopenings::store, &secret)?)
        .acting_as(&member)
        .json(json!({"revision": 1}))
        .await
        .assert_not_found();
    app.put(route!(task_subtask_orders::update, &secret)?)
        .acting_as(&member)
        .json(json!({"ids": [secret_subtask.id]}))
        .await
        .assert_not_found();
    app.post(route!(task_promotions::store, &secret_subtask)?)
        .acting_as(&member)
        .json(json!({"revision": 1}))
        .await
        .assert_not_found();

    // Assigned task: CAN complete, reopen, add subtask, and comment; CANNOT edit definition or delete (403).
    app.post(route!(task_completions::store, &assigned_private_source)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect();
    app.post(route!(task_reopenings::store, &assigned_private_source)?)
        .acting_as(&member)
        .json(json!({"revision": 2}))
        .await
        .assert_redirect();
    app.post(route!(tasks::store)?)
        .acting_as(&member)
        .json(json!({"title": "My checklist item", "parent_id": assigned_private_source.id}))
        .await
        .assert_redirect();
    app.post(route!(comments::store)?)
        .acting_as(&member)
        .json(json!({"entity_type": "task", "entity_id": assigned_private_source.id, "body": "Working on it"}))
        .await
        .assert_redirect();
    app.patch(route!(tasks::update, &assigned_private_source)?)
        .acting_as(&member)
        .json(json!({"revision": 3, "title": "Renamed"}))
        .await
        .assert_forbidden();
    app.delete(route!(tasks::destroy, &assigned_private_source)?)
        .acting_as(&member)
        .json(json!({"revision": 3, "op": OP}))
        .await
        .assert_forbidden();

    // ACCESS-B04 & ACCESS-I07: private source_note is redacted (`null`), visible source_note is shown;
    // assigned task has can_edit=false & can_delete=false; own task has can_edit=true & can_delete=true.
    app.get(format!(
        "{}?panel={}",
        route!(tasks::index)?,
        assigned_private_source.id
    ))
    .acting_as(&member)
    .await
    .assert_inertia()
    .equals("detail.can_edit", false)
    .equals("detail.can_delete", false)
    .equals("detail.source_note", serde_json::Value::Null)
    .equals("detail.subtasks.0.can_edit", true)
    .equals("detail.subtasks.0.can_delete", true);
    app.get(format!("{}?panel={}", route!(tasks::index)?, assigned_shared_source.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("detail.source_note.title", "Team Sync");
    app.get(format!("{}?panel={}", route!(tasks::index)?, own.id))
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
async fn access_i04_b03_subtask_only_parent_redacts_metadata_across_views_facets_people_and_search(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let member_person = create!(Person::factory() {
        full_name: "Subtask Owner",
        user_id: member.id,
        is_assignable: true,
    })
    .await?;
    let other_person = create!(Person::factory() {
        full_name: "Parent Owner",
        is_assignable: true,
    })
    .await?;
    let committee = Committee::factory().named("Executive Board").create().await?;

    let parent = create!(Task::factory() {
        title: "Board Pack",
        description: "Secret board notes ZYX987",
        status: TaskStatus::NextAction,
        priority: TaskPriority::Urgent,
        due_date: laravel::time::civil::date(2020, 1, 1),
        owner_id: other_person.id,
        committee_id: committee.id,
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
    let sibling = create!(Task::factory() {
        title: "Confidential financial annex",
        parent_id: parent.id,
        sort_order: 1,
        created_by: admin.id,
        owner_id: other_person.id,
    })
    .await?;

    // Parent shows title + own subtask only; all metadata redacted; excluded from every metadata view count.
    app.get(format!("{}?view=all&panel={}", route!(tasks::index)?, parent.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("tasks.data", 1)
        .equals("counts.all", 1)
        .equals("counts.overdue", 0)
        .equals("counts.today", 0)
        .equals("counts.upcoming", 0)
        .equals("counts.next", 0)
        .equals("counts.waiting", 0)
        .equals("counts.inbox", 0)
        .equals("counts.completed", 0)
        .equals("counts.trash", 0)
        .equals("tasks.data.0.title", "Board Pack")
        .equals("tasks.data.0.subtask_only", true)
        .equals("tasks.data.0.description", serde_json::Value::Null)
        .equals("tasks.data.0.priority", serde_json::Value::Null)
        .equals("tasks.data.0.due_date", serde_json::Value::Null)
        .equals("tasks.data.0.owner", serde_json::Value::Null)
        .equals("tasks.data.0.committee", serde_json::Value::Null)
        .equals("detail.id", parent.id.to_string())
        .equals("detail.subtask_only", true)
        .equals("detail.description", serde_json::Value::Null)
        .equals("detail.priority", serde_json::Value::Null)
        .equals("detail.due_date", serde_json::Value::Null)
        .equals("detail.owner", serde_json::Value::Null)
        .equals("detail.can_comment", false)
        .equals("detail.can_edit", false)
        .equals("detail.can_delete", false)
        .has_count("detail.subtasks", 1)
        .equals("detail.subtasks.0.title", "Prepare slide 3")
        .equals("detail.subtasks.0.can_edit", false)
        .equals("detail.subtasks.0.can_delete", false);

    // Metadata facets (priority=urgent, owner=other_person, committee) must NOT match `subtask_only` parent.
    app.get(format!("{}?view=all&priority=urgent", route!(tasks::index)?))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("tasks.data", 0);
    app.get(format!("{}?view=all&owner={}", route!(tasks::index)?, other_person.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("tasks.data", 0);
    app.get(format!("{}?view=all&committee={}", route!(tasks::index)?, committee.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("tasks.data", 0);

    // Cannot complete, comment on, reorder, or add subtasks to the parent (403).
    app.post(route!(task_completions::store, &parent)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_forbidden();
    app.post(route!(comments::store)?)
        .acting_as(&member)
        .json(json!({"entity_type": "task", "entity_id": parent.id, "body": "Peek"}))
        .await
        .assert_forbidden();
    app.put(route!(task_subtask_orders::update, &parent)?)
        .acting_as(&member)
        .json(json!({"ids": [own_subtask.id, sibling.id]}))
        .await
        .assert_forbidden();
    app.post(route!(tasks::store)?)
        .acting_as(&member)
        .json(json!({"title": "Injected subtask", "parent_id": parent.id}))
        .await
        .assert_forbidden();

    // Cannot edit, promote, or delete the admin-created subtask (403); CAN complete it; sibling is 404.
    app.patch(route!(tasks::update, &own_subtask)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "title": "Renamed"}))
        .await
        .assert_forbidden();
    app.post(route!(task_promotions::store, &own_subtask)?)
        .acting_as(&member)
        .json(json!({"revision": 1}))
        .await
        .assert_forbidden();
    app.delete(route!(tasks::destroy, &own_subtask)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_forbidden();
    app.post(route!(task_completions::store, &sibling)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_not_found();
    app.post(route!(task_completions::store, &own_subtask)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect();

    // Parent description & metadata must not leak in Search, Home, People, or Committees.
    let desc_search = app
        .get(format!("{}?q=ZYX987", route!(search::index)?))
        .acting_as(&member)
        .await;
    desc_search.assert_ok();
    assert_eq!(desc_search.json()["hits"].as_array().unwrap().len(), 0);

    app.get(route!(home::show)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("home.overdue.count", 0)
        .equals("home.today.count", 0);
    app.get(format!("{}?panel={}", route!(people::index)?, other_person.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("detail.tasks", 0);
    app.get(route!(committees::index)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("counts.all", 0);

    Ok(())
}

#[laravel::test]
async fn access_b05_kpis_enforce_visibility_auto_ownership_and_creator_or_admin_only_targets(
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
        category: "Private",
        created_by: admin.id,
    })
    .await?;
    let owned = create!(Kpi::factory() {
        name: "Support SLA",
        category: "Service",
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
        .equals("categories", json!(["Service"]))
        .equals("counts.all", 1);

    // Hidden KPI returns 404 on readings, targets, update, delete, and comment.
    app.post(route!(kpi_readings::store, &secret)?)
        .acting_as(&owner_user)
        .json(json!({"reading_date": "2026-08-01", "value": "50"}))
        .await
        .assert_not_found();
    app.put(route!(kpi_targets::update, &secret)?)
        .acting_as(&owner_user)
        .json(json!({"items": [{"year": 2026, "period": 3, "target_value": "50"}]}))
        .await
        .assert_not_found();
    app.patch(route!(kpis::update, &secret)?)
        .acting_as(&owner_user)
        .json(json!({"revision": 1, "name": "Hijacked"}))
        .await
        .assert_not_found();
    app.delete(route!(kpis::destroy, &secret)?)
        .acting_as(&owner_user)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_not_found();
    app.post(route!(comments::store)?)
        .acting_as(&owner_user)
        .json(json!({"entity_type": "kpi", "entity_id": secret.id, "body": "Hi"}))
        .await
        .assert_not_found();

    // Assigned KPI owner CAN log readings & comment, CANNOT set targets, edit definition, delete, or reorder (403).
    app.post(route!(kpi_readings::store, &owned)?)
        .acting_as(&owner_user)
        .json(json!({"reading_date": "2026-08-01", "value": "95"}))
        .await
        .assert_redirect();
    app.post(route!(comments::store)?)
        .acting_as(&owner_user)
        .json(json!({"entity_type": "kpi", "entity_id": owned.id, "body": "Q3 reading logged"}))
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
    app.put(route!(kpi_orders::update)?)
        .acting_as(&owner_user)
        .json(json!({"ids": [owned.id]}))
        .await
        .assert_forbidden();

    // Assigned KPI detail marks definition and targets read-only and hides delete.
    app.get(format!("{}?panel={}", route!(kpis::index)?, owned.id))
        .acting_as(&owner_user)
        .await
        .assert_inertia()
        .equals("detail.can_edit", false)
        .equals("detail.can_delete", false)
        .equals("detail.can_set_targets", false);

    // Non-owner member (even with `all` scope) CANNOT set targets on someone else's owned KPI.
    app.get(format!("{}?panel={}", route!(kpis::index)?, owned.id))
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

    // Member creating their own KPI auto-owns it and CAN set targets, edit, and delete it.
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
    app.get(format!("{}?panel={}", route!(kpis::index)?, mine.id))
        .acting_as(&owner_user)
        .await
        .assert_inertia()
        .equals("detail.can_edit", true)
        .equals("detail.can_delete", true)
        .equals("detail.can_set_targets", true);
    app.put(route!(kpi_targets::update, &mine)?)
        .acting_as(&owner_user)
        .json(json!({"items": [{"year": 2026, "period": 3, "target_value": "50"}]}))
        .await
        .assert_redirect();

    Ok(())
}

#[laravel::test]
async fn access_b06_notes_restrict_participants_to_content_and_hide_unrelated_notes(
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
        content: "- [ ] Secret item",
        created_by: admin.id,
    })
    .await?;
    let shared = create!(Note::factory() {
        title: "Shared with Noura",
        content: "- [ ] Review @Noura",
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

    // Hidden note returns 404 on every endpoint.
    app.get(route!(note_exports::show, secret.id, "docx")?)
        .acting_as(&member)
        .await
        .assert_not_found();
    app.patch(route!(notes::update, &secret)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "content": "Nope"}))
        .await
        .assert_not_found();
    app.patch(route!(note_checklist_items::update, &secret, 0)?)
        .acting_as(&member)
        .json(json!({"revision": 1}))
        .await
        .assert_not_found();
    app.post(route!(note_archives::store, &secret)?)
        .acting_as(&member)
        .json(json!({"revision": 1}))
        .await
        .assert_not_found();
    app.delete(route!(notes::destroy, &secret)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_not_found();

    // Mentioned participant CAN export, toggle checklist items, and edit content ONLY.
    app.get(format!("{}?panel={}", route!(notes::index)?, shared.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("detail.can_edit", false)
        .equals("detail.can_delete", false);
    app.get(route!(note_exports::show, shared.id, "docx")?)
        .acting_as(&member)
        .await
        .assert_ok();
    app.patch(route!(note_checklist_items::update, &shared, 0)?)
        .acting_as(&member)
        .json(json!({"revision": 1}))
        .await
        .assert_redirect();
    app.patch(route!(notes::update, &shared)?)
        .acting_as(&member)
        .json(json!({"revision": 2, "content": "- [x] Updated body by @Noura"}))
        .await
        .assert_redirect();

    // Mentioned participant CANNOT edit metadata, archive, link tasks, or delete (403).
    app.patch(route!(notes::update, &shared)?)
        .acting_as(&member)
        .json(json!({"revision": 3, "title": "Hijacked title"}))
        .await
        .assert_forbidden();
    app.patch(route!(notes::update, &shared)?)
        .acting_as(&member)
        .json(json!({"revision": 3, "tags": ["hijacked"]}))
        .await
        .assert_forbidden();
    app.post(route!(note_archives::store, &shared)?)
        .acting_as(&member)
        .json(json!({"revision": 3}))
        .await
        .assert_forbidden();
    app.post(route!(note_tasks::store, &shared)?)
        .acting_as(&member)
        .json(json!({"title": "Injected task"}))
        .await
        .assert_forbidden();
    app.delete(route!(notes::destroy, &shared)?)
        .acting_as(&member)
        .json(json!({"revision": 3, "op": OP}))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn access_i03_b07_b08_b09_b10_committees_people_comments_search_and_home_enforce_isolation(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let colleague = Person::factory().named("Colleague").create().await?;
    let hidden_committee = Committee::factory().named("Audit Committee").create().await?;

    let secret_task = create!(Task::factory() {
        title: "TopSecretTaskAlpha",
        due_date: laravel::time::today().saturating_sub(laravel::time::ToSpan::days(2)),
        created_by: admin.id,
        owner_id: colleague.id,
        committee_id: hidden_committee.id,
    })
    .await?;
    let secret_comment = create!(Comment {
        entity_type: "task".to_owned(),
        entity_id: secret_task.id,
        body: "Secret comment".to_owned(),
        created_by: admin.id,
    })
    .await?;
    let secret_note = create!(Note::factory() {
        title: "TopSecretNoteAlpha",
        created_by: admin.id,
        committee_id: hidden_committee.id,
    })
    .await?;
    secret_note.people().sync([colleague.id]).await?;
    create!(Kpi::factory() {
        name: "TopSecretKpiAlpha",
        created_by: admin.id,
    })
    .await?;

    // People directory is read-only; create/update/delete return 403, and detail marks read-only.
    app.get(format!("{}?panel={}", route!(people::index)?, colleague.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("detail.can_edit", false)
        .equals("detail.can_delete", false)
        .has_count("detail.tasks", 0)
        .has_count("detail.recent_notes", 0);
    app.post(route!(people::store)?)
        .acting_as(&member)
        .form([("full_name", "Unauthorized")])
        .await
        .assert_forbidden();
    app.patch(route!(people::update, &colleague)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "full_name": "Renamed"}))
        .await
        .assert_forbidden();
    app.delete(route!(people::destroy, &colleague)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_forbidden();

    // Committees: hidden committee returns 0 in list/counts, null detail, 0 search hits, and 404 on committee_tasks.
    app.get(route!(committees::index)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .has_count("committees.data", 0)
        .equals("counts.all", 0);
    app.get(format!("{}?panel={}", route!(committees::index)?, hidden_committee.id))
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("detail", serde_json::Value::Null);
    app.post(route!(committee_tasks::store, &hidden_committee)?)
        .acting_as(&member)
        .json(json!({"title": "Probe"}))
        .await
        .assert_not_found();
    app.post(route!(committees::store)?)
        .acting_as(&member)
        .form([("name", "Unauthorized")])
        .await
        .assert_forbidden();
    app.put(route!(committee_orders::update)?)
        .acting_as(&member)
        .json(json!({"ids": [hidden_committee.id]}))
        .await
        .assert_forbidden();

    // Global search returns zero hits for hidden items and hidden committees.
    let found = app
        .get(format!("{}?q=TopSecret", route!(search::index)?))
        .acting_as(&member)
        .await;
    found.assert_ok();
    assert_eq!(found.json()["hits"].as_array().unwrap().len(), 0);

    let committee_search = app
        .get(format!("{}?q=Audit", route!(search::index)?))
        .acting_as(&member)
        .await;
    committee_search.assert_ok();
    assert_eq!(committee_search.json()["hits"].as_array().unwrap().len(), 0);

    // Home dashboard & sidebar counts hold zero hidden tasks.
    app.get(route!(home::show)?)
        .acting_as(&member)
        .await
        .assert_inertia()
        .equals("nav.overdue", 0)
        .equals("nav.kpis", 0)
        .equals("home.overdue.count", 0)
        .equals("home.today.count", 0);

    // Commenting, liking, pinning, or deleting a comment on a hidden task returns 404 (ACCESS-B09).
    app.post(route!(comments::store)?)
        .acting_as(&member)
        .json(json!({"entity_type": "task", "entity_id": secret_task.id, "body": "Hi"}))
        .await
        .assert_not_found();
    app.post(route!(comment_likes::store, &secret_comment)?)
        .acting_as(&member)
        .await
        .assert_not_found();
    app.post(route!(comment_pins::store, &secret_comment)?)
        .acting_as(&member)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn access_i05_i06_b11_bulk_operations_and_foreign_ids_enforce_ownership_boundaries(
    app: Application,
) -> laravel::Result<()> {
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
    let my_other_task = create!(Task::factory() {
        title: "My second task",
        created_by: member.id,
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

    // Grouping another user's task is refused.
    app.post(route!(task_groups::store)?)
        .acting_as(&member)
        .json(json!({"title": "Stolen group", "ids": [my_other_task.id, admin_parent.id]}))
        .await
        .assert_unprocessable();
    assert!(Task::find(admin_parent.id).await?.unwrap().parent_id.is_none());

    app.post(route!(task_deletions::store)?)
        .acting_as(&member)
        .json(json!({"op": OP, "ids": [my_task.id, admin_parent.id]}))
        .await
        .assert_redirect();
    assert!(Task::find(my_task.id).await?.unwrap().deleted_at.is_some());
    assert!(Task::find(admin_parent.id).await?.unwrap().deleted_at.is_none());
    assert!(Task::find(admin_subtask.id).await?.unwrap().deleted_at.is_none());

    // Restoring an admin's bulk delete op does not restore the admin's deleted tasks.
    let admin_deleted = create!(Task::factory() {
        title: "Admin trashed",
        created_by: admin.id,
    })
    .await?;
    app.post(route!(task_deletions::store)?)
        .acting_as(&admin)
        .json(json!({"op": OP2, "ids": [admin_deleted.id]}))
        .await
        .assert_redirect();
    app.delete(route!(task_deletions::destroy, OP2)?)
        .acting_as(&member)
        .await
        .assert_redirect();
    assert!(Task::find(admin_deleted.id).await?.unwrap().deleted_at.is_some());

    // 2. Bulk note delete, archive, and tag must ignore shared/hidden notes.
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

    app.post(route!(note_deletions::store)?)
        .acting_as(&member)
        .json(json!({"op": OP, "ids": [shared_note.id, secret_note.id]}))
        .await
        .assert_redirect();
    assert!(Note::find(shared_note.id).await?.unwrap().deleted_at.is_none());
    assert!(Note::find(secret_note.id).await?.unwrap().deleted_at.is_none());

    app.post(route!(note_bulk_archives::store)?)
        .acting_as(&member)
        .json(json!({"ids": [shared_note.id, secret_note.id]}))
        .await
        .assert_redirect();
    assert!(Note::find(shared_note.id).await?.unwrap().archived_at.is_none());
    assert!(Note::find(secret_note.id).await?.unwrap().archived_at.is_none());

    app.post(route!(note_bulk_tags::store)?)
        .acting_as(&member)
        .json(json!({"ids": [shared_note.id, secret_note.id], "tag": "hijacked"}))
        .await
        .assert_redirect();
    assert!(Note::find(shared_note.id).await?.unwrap().tags.0.is_empty());
    assert_eq!(
        Note::find(secret_note.id).await?.unwrap().tags.0,
        vec!["confidential-tag"]
    );

    // 3. Notes tags, attachable_tasks, and shared note's linked tasks hide other users' records.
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
        .has_count("attachable_tasks", 1)
        .equals("attachable_tasks.0.title", "My second task");

    // 4. Shared committee detail excludes hidden tasks and notes.
    let resp = app
        .get(format!("{}?panel={}", route!(committees::index)?, committee.id))
        .acting_as(&member)
        .await;
    let detail = resp.assert_inertia();
    let visible_tasks = detail.prop("detail.tasks").unwrap().as_array().unwrap();
    let visible_notes = detail.prop("detail.notes").unwrap().as_array().unwrap();
    assert!(
        !visible_tasks
            .iter()
            .any(|entry| entry["id"] == admin_parent.id.to_string())
    );
    assert!(
        !visible_notes
            .iter()
            .any(|entry| entry["id"] == secret_note.id.to_string())
    );

    // 5. Cannot link a new or updated task/note to a hidden committee, nor a task to a hidden/shared note (ACCESS-I05).
    let hidden_committee = Committee::factory().named("Executive Only").create().await?;
    app.post(route!(tasks::store)?)
        .acting_as(&member)
        .json(json!({"title": "Probe", "committee_id": hidden_committee.id}))
        .await
        .assert_not_found();
    app.patch(route!(tasks::update, &my_other_task)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "committee_id": hidden_committee.id}))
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

#[laravel::test]
async fn access_i01_hidden_records_are_not_found_before_input_is_validated(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let task = create!(Task::factory() { created_by: admin.id }).await?;
    let note = create!(Note::factory() { created_by: admin.id }).await?;
    let kpi = create!(Kpi::factory() { created_by: admin.id }).await?;
    let hidden_committee = Committee::factory().named("Hidden Committee").create().await?;
    let visible_committee = Committee::factory().named("Visible Committee").create().await?;
    create!(Task::factory() {
        created_by: member.id,
        committee_id: visible_committee.id,
    })
    .await?;

    // An empty body must not answer with validation errors, which would confirm the record exists.
    let probes = [
        ("POST", route!(task_completions::store, &task)?),
        ("DELETE", route!(task_completions::destroy, &task)?),
        ("POST", route!(task_closures::store, &task)?),
        ("DELETE", route!(task_closures::destroy, &task)?),
        ("POST", route!(task_snoozes::store, &task)?),
        ("DELETE", route!(task_snoozes::destroy, &task)?),
        ("POST", route!(task_reopenings::store, &task)?),
        ("POST", route!(task_restorations::store, &task)?),
        ("POST", route!(task_promotions::store, &task)?),
        ("PUT", route!(task_subtask_orders::update, &task)?),
        ("PATCH", route!(tasks::update, &task)?),
        ("DELETE", route!(tasks::destroy, &task)?),
        ("PATCH", route!(notes::update, &note)?),
        ("DELETE", route!(notes::destroy, &note)?),
        ("POST", route!(note_archives::store, &note)?),
        ("DELETE", route!(note_archives::destroy, &note)?),
        ("POST", route!(note_restorations::store, &note)?),
        ("POST", route!(note_tasks::store, &note)?),
        ("PATCH", route!(note_checklist_items::update, &note, 0)?),
        ("PATCH", route!(kpis::update, &kpi)?),
        ("DELETE", route!(kpis::destroy, &kpi)?),
        ("POST", route!(kpi_restorations::store, &kpi)?),
        ("POST", route!(kpi_readings::store, &kpi)?),
        ("PUT", route!(kpi_targets::update, &kpi)?),
        ("PATCH", route!(committees::update, &hidden_committee)?),
        ("DELETE", route!(committees::destroy, &hidden_committee)?),
        ("POST", route!(committee_restorations::store, &hidden_committee)?),
        ("POST", route!(committee_tasks::store, &hidden_committee)?),
    ];
    for (method, url) in probes {
        let request = match method {
            "POST" => app.post(url),
            "PUT" => app.put(url),
            "PATCH" => app.patch(url),
            _ => app.delete(url),
        };
        request.acting_as(&member).json(json!({})).await.assert_not_found();
    }

    // A committee the member can see is read-only: 403, not 404.
    app.patch(route!(committees::update, &visible_committee)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "name": "Renamed"}))
        .await
        .assert_forbidden();
    app.delete(route!(committees::destroy, &visible_committee)?)
        .acting_as(&member)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_forbidden();

    // Forbidden admin/people/reorder endpoints also authorize before validating input (403, not 422).
    let person = Person::factory().create().await?;
    let forbidden_probes = [
        ("PATCH", route!(users::update, &admin)?),
        ("PUT", route!(user_people::update, &admin)?),
        ("POST", route!(updates::store)?),
        ("PUT", route!(committee_orders::update)?),
        ("PUT", route!(kpi_orders::update)?),
        ("PATCH", route!(people::update, &person)?),
        ("DELETE", route!(people::destroy, &person)?),
        ("POST", route!(person_restorations::store, &person)?),
        ("POST", route!(person_deletions::store)?),
    ];
    for (method, url) in forbidden_probes {
        let request = match method {
            "POST" => app.post(url),
            "PUT" => app.put(url),
            "PATCH" => app.patch(url),
            _ => app.delete(url),
        };
        request.acting_as(&member).json(json!({})).await.assert_forbidden();
    }

    Ok(())
}

#[laravel::test]
async fn access_i07_shared_admin_permission_follows_user_policy_not_scope(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let full_workspace_member = User::factory().create().await?;
    let scoped_member = User::factory().scoped().create().await?;

    for (user, can_administer) in [(&admin, true), (&full_workspace_member, false), (&scoped_member, false)] {
        app.get(route!(home::show)?)
            .acting_as(user)
            .await
            .assert_inertia()
            .equals("user.can_administer", can_administer)
            .missing("user.is_admin");
    }

    Ok(())
}

#[laravel::test]
async fn access_i07_person_account_and_grant_access_follow_user_policy_not_scope(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let full_workspace_member = User::factory().create().await?;
    let linked_user = User::factory().scoped().create().await?;
    let linked = create!(Person::factory() {
        full_name: "Linked Person",
        user_id: linked_user.id,
    })
    .await?;
    let unlinked = Person::factory().named("Unlinked Person").create().await?;

    let panel = |person: &Person| format!("{}?panel={}", route!(people::index).unwrap(), person.id);

    app.get(panel(&linked))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("detail.account.email", &linked_user.email)
        .equals("detail.can_grant_access", false);
    app.get(panel(&unlinked))
        .acting_as(&admin)
        .await
        .assert_inertia()
        .equals("detail.account", serde_json::Value::Null)
        .equals("detail.can_grant_access", true);

    // Seeing the whole workspace is not administering it.
    app.get(panel(&linked))
        .acting_as(&full_workspace_member)
        .await
        .assert_inertia()
        .equals("detail.account", serde_json::Value::Null)
        .equals("detail.can_grant_access", false);
    app.get(panel(&unlinked))
        .acting_as(&full_workspace_member)
        .await
        .assert_inertia()
        .equals("detail.can_grant_access", false);
    app.post(route!(person_users::store, &unlinked)?)
        .acting_as(&full_workspace_member)
        .json(json!({"email": "sneaky@office.sa", "role": "admin", "access_scope": "all"}))
        .await
        .assert_forbidden();

    Ok(())
}

#[laravel::test]
async fn access_b02_b03_subtask_flags_follow_the_creator_rule(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let full_workspace_member = User::factory().create().await?;
    let member = User::factory().scoped().create().await?;
    let member_person = create!(Person::factory() {
        full_name: "Assigned Member",
        user_id: member.id,
        is_assignable: true,
    })
    .await?;
    let parent = create!(Task::factory() {
        title: "Assigned parent",
        created_by: admin.id,
        owner_id: member_person.id,
    })
    .await?;
    let mine = create!(Task::factory() {
        title: "Member's subtask",
        parent_id: parent.id,
        sort_order: 1,
        created_by: member.id,
    })
    .await?;
    let admins = create!(Task::factory() {
        title: "Admin's subtask",
        parent_id: parent.id,
        sort_order: 2,
        created_by: admin.id,
    })
    .await?;
    let finished = create!(Task::factory().completed() {
        title: "Member's finished subtask",
        parent_id: parent.id,
        sort_order: 3,
        created_by: member.id,
    })
    .await?;

    let flags = async |viewer: &User| -> laravel::Result<Vec<(String, bool, bool)>> {
        let page = app
            .get(format!("{}?view=all&panel={}", route!(tasks::index)?, parent.id))
            .acting_as(viewer)
            .await;
        let subtasks = page
            .assert_inertia()
            .prop("detail.subtasks")
            .cloned()
            .unwrap_or_default();
        Ok(subtasks
            .as_array()
            .unwrap()
            .iter()
            .map(|subtask| {
                (
                    subtask["id"].as_str().unwrap().to_owned(),
                    subtask["can_edit"].as_bool().unwrap(),
                    subtask["can_delete"].as_bool().unwrap(),
                )
            })
            .collect())
    };
    let find = |all: &[(String, bool, bool)], task: &Task| {
        all.iter()
            .find(|(id, _, _)| *id == task.id.to_string())
            .map(|(_, edit, delete)| (*edit, *delete))
            .unwrap()
    };

    // The assigned member changes only what they created; a finished subtask is not renamed.
    let seen = flags(&member).await?;
    assert_eq!(find(&seen, &mine), (true, true));
    assert_eq!(find(&seen, &admins), (false, false));
    assert_eq!(find(&seen, &finished), (false, true));

    // The full workspace changes every subtask, under the same finished-subtask rule.
    let seen = flags(&full_workspace_member).await?;
    assert_eq!(find(&seen, &mine), (true, true));
    assert_eq!(find(&seen, &admins), (true, true));
    assert_eq!(find(&seen, &finished), (false, true));

    // The server agrees with the flags.
    app.patch(route!(tasks::update, &admins)?)
        .acting_as(&member)
        .json(json!({"revision": admins.revision, "title": "Renamed"}))
        .await
        .assert_forbidden();
    app.patch(route!(tasks::update, &admins)?)
        .acting_as(&full_workspace_member)
        .json(json!({"revision": admins.revision, "title": "Renamed by staff"}))
        .await
        .assert_redirect();
    assert_eq!(Task::find_or_fail(admins.id).await?.title, "Renamed by staff");

    Ok(())
}

#[laravel::test]
async fn access_i06_bulk_writes_reach_others_records_only_for_the_full_workspace(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let full_workspace_member = User::factory().create().await?;
    let task = create!(Task::factory() {
        title: "Admin task",
        created_by: admin.id,
    })
    .await?;
    let note = create!(Note::factory() {
        title: "Admin note",
        created_by: admin.id,
    })
    .await?;

    app.post(route!(note_bulk_tags::store)?)
        .acting_as(&full_workspace_member)
        .json(json!({"ids": [note.id], "tag": "staff"}))
        .await
        .assert_redirect();
    assert!(Note::find_or_fail(note.id).await?.tags.0.contains(&"staff".to_owned()));

    app.post(route!(note_bulk_archives::store)?)
        .acting_as(&full_workspace_member)
        .json(json!({"ids": [note.id]}))
        .await
        .assert_redirect();
    assert!(Note::find_or_fail(note.id).await?.archived_at.is_some());

    app.post(route!(note_deletions::store)?)
        .acting_as(&full_workspace_member)
        .json(json!({"op": OP2, "ids": [note.id]}))
        .await
        .assert_redirect();
    assert!(Note::find_or_fail(note.id).await?.deleted_at.is_some());
    app.delete(route!(note_deletions::destroy, OP2)?)
        .acting_as(&full_workspace_member)
        .await
        .assert_redirect();
    assert!(Note::find_or_fail(note.id).await?.deleted_at.is_none());

    app.post(route!(task_deletions::store)?)
        .acting_as(&full_workspace_member)
        .json(json!({"op": OP, "ids": [task.id]}))
        .await
        .assert_redirect();
    assert!(Task::find_or_fail(task.id).await?.deleted_at.is_some());
    app.delete(route!(task_deletions::destroy, OP)?)
        .acting_as(&full_workspace_member)
        .await
        .assert_redirect();
    assert!(Task::find_or_fail(task.id).await?.deleted_at.is_none());

    Ok(())
}

#[laravel::test]
async fn access_i01_members_still_reach_their_own_trashed_and_completed_records(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let member_person = create!(Person::factory() {
        full_name: "Restoring Member",
        user_id: member.id,
        is_assignable: true,
    })
    .await?;
    let task = create!(Task::factory() { created_by: member.id }).await?;
    let note = create!(Note::factory() { created_by: member.id }).await?;
    let kpi = create!(Kpi::factory() { created_by: member.id }).await?;
    let assigned = create!(Task::factory() {
        created_by: admin.id,
        owner_id: member_person.id,
    })
    .await?;

    // The view check that now runs before validation must still find a trashed record its creator may restore.
    app.delete(route!(tasks::destroy, &task)?)
        .acting_as(&member)
        .json(json!({"revision": task.revision, "op": OP}))
        .await
        .assert_redirect();
    let trashed = Task::find_or_fail(task.id).await?;
    app.post(route!(task_restorations::store, &trashed)?)
        .acting_as(&member)
        .json(json!({"revision": trashed.revision, "op": OP}))
        .await
        .assert_redirect();
    assert!(Task::find_or_fail(task.id).await?.deleted_at.is_none());

    app.delete(route!(notes::destroy, &note)?)
        .acting_as(&member)
        .json(json!({"revision": note.revision, "op": OP2}))
        .await
        .assert_redirect();
    let trashed = Note::find_or_fail(note.id).await?;
    app.post(route!(note_restorations::store, &trashed)?)
        .acting_as(&member)
        .json(json!({"revision": trashed.revision, "op": OP2}))
        .await
        .assert_redirect();
    assert!(Note::find_or_fail(note.id).await?.deleted_at.is_none());

    let kpi_op = "0195c1f0-0000-7000-8000-000000000033";
    app.delete(route!(kpis::destroy, &kpi)?)
        .acting_as(&member)
        .json(json!({"revision": kpi.revision, "op": kpi_op}))
        .await
        .assert_redirect();
    let trashed = Kpi::find_or_fail(kpi.id).await?;
    app.post(route!(kpi_restorations::store, &trashed)?)
        .acting_as(&member)
        .json(json!({"revision": trashed.revision, "op": kpi_op}))
        .await
        .assert_redirect();
    assert!(Kpi::find_or_fail(kpi.id).await?.deleted_at.is_none());

    // An assigned owner (not the creator) completes and un-completes the task.
    let complete_op = "0195c1f0-0000-7000-8000-000000000044";
    app.post(route!(task_completions::store, &assigned)?)
        .acting_as(&member)
        .json(json!({"revision": assigned.revision, "op": complete_op, "force": true}))
        .await
        .assert_redirect();
    assert_eq!(Task::find_or_fail(assigned.id).await?.status, TaskStatus::Completed);
    app.delete(route!(task_completions::destroy, &assigned)?)
        .acting_as(&member)
        .json(json!({"op": complete_op}))
        .await
        .assert_redirect();
    assert_ne!(Task::find_or_fail(assigned.id).await?.status, TaskStatus::Completed);

    Ok(())
}

#[laravel::test]
async fn access_i08_unlinked_own_member_never_matches_unassigned_records(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let unlinked = User::factory().scoped().create().await?;

    // Unassigned records (`owner_id IS NULL`) created by another user must never match a `None` linked person.
    let unassigned_task = create!(Task::factory() {
        title: "Unassigned executive task",
        created_by: admin.id,
    })
    .await?;
    let unassigned_kpi = create!(Kpi::factory() {
        name: "Unassigned executive KPI",
        created_by: admin.id,
    })
    .await?;

    app.get(route!(tasks::index)?)
        .acting_as(&unlinked)
        .await
        .assert_inertia()
        .equals("counts.all", 0);
    app.get(route!(kpis::index)?)
        .acting_as(&unlinked)
        .await
        .assert_inertia()
        .equals("counts.all", 0);
    app.patch(route!(tasks::update, &unassigned_task)?)
        .acting_as(&unlinked)
        .json(json!({"revision": 1, "title": "Hijacked"}))
        .await
        .assert_not_found();
    app.patch(route!(kpis::update, &unassigned_kpi)?)
        .acting_as(&unlinked)
        .json(json!({"revision": 1, "name": "Hijacked"}))
        .await
        .assert_not_found();

    let found = app
        .get(format!("{}?q=Unassigned", route!(search::index)?))
        .acting_as(&unlinked)
        .await;
    found.assert_ok();
    assert_eq!(found.json()["hits"].as_array().unwrap().len(), 0);

    Ok(())
}

fn app_with_mcp_enabled() -> Application {
    app::testing::configure().with_env("MCP_ENABLED", "true").create()
}

#[laravel::test(app = app_with_mcp_enabled)]
async fn access_b01_b12_deactivated_member_is_denied_on_next_request_across_web_and_mcp(
    app: Application,
) -> laravel::Result<()> {
    let mut member = User::factory().create().await?;
    let connected = crate::mcp_sign_in::connect(&member).await?;

    // Active browser session via real login.
    let browser = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", member.email.as_str()), ("password", "password")])
        .await;
    browser.assert_redirect_to(route!(home::show)?);

    // Flip `is_active = false` directly (live DB status change).
    update!(member { is_active: false }).await?;

    // Web session is terminated and redirected to login on the very next request.
    app.get(route!(home::show)?)
        .with_cookies_from(&browser)
        .await
        .assert_redirect_to(route!(sessions::create)?)
        .assert_guest();

    // MCP bearer token is rejected with 401 on the very next request.
    app.post(route!(mcp::store)?)
        .header("authorization", format!("Bearer {}", connected.access_token))
        .header("accept", "application/json, text/event-stream")
        .json(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "1.0" }
            }
        }))
        .await
        .assert_status(401);

    Ok(())
}

#[laravel::test]
async fn access_b12_i07_role_and_scope_demotion_take_effect_on_next_request_of_active_session(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().admin().create().await?;
    let owner_person = create!(Person::factory() {
        full_name: "KPI Owner",
        user_id: owner.id,
        is_assignable: true,
    })
    .await?;
    let mut acting = User::factory().admin().create().await?;

    let other_task = create!(Task::factory() {
        title: "Board task",
        created_by: owner.id,
    })
    .await?;
    let other_note = create!(Note::factory() {
        title: "Board confidential minutes",
        created_by: owner.id,
    })
    .await?;
    let other_kpi = create!(Kpi::factory() {
        name: "Executive KPI",
        created_by: owner.id,
        owner_id: owner_person.id,
        frequency: Frequency::Monthly,
    })
    .await?;

    let browser = app
        .post(route!(sessions::store)?)
        .from(&route!(sessions::create)?)
        .form([("email", acting.email.as_str()), ("password", "password")])
        .await;
    browser.assert_redirect_to(route!(home::show)?);

    // While admin: full admin access and `can_administer: true`.
    app.get(route!(users::index)?)
        .with_cookies_from(&browser)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("user.can_administer", true);

    // Demote to `Member` with `AccessScope::All`: admin routes & creator-only KPI targets immediately return 403.
    update!(acting {
        role: Role::Member,
        access_scope: AccessScope::All,
    })
    .await?;

    for admin_route in [
        route!(users::index)?,
        route!(admin_settings::index)?,
        route!(jobs::index)?,
        route!(exports::show)?,
    ] {
        app.get(admin_route)
            .with_cookies_from(&browser)
            .await
            .assert_forbidden();
    }

    app.get(format!("{}?panel={}", route!(kpis::index)?, other_kpi.id))
        .with_cookies_from(&browser)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("user.can_administer", false)
        .equals("detail.can_set_targets", false);
    app.put(route!(kpi_targets::update, &other_kpi)?)
        .with_cookies_from(&browser)
        .json(json!({ "items": [{ "year": 2026, "period": 1, "target": 100.0 }] }))
        .await
        .assert_forbidden();

    // Demote further to `AccessScope::Own`: very next request hides other users' records (404).
    update!(acting {
        access_scope: AccessScope::Own,
    })
    .await?;

    app.get(route!(tasks::index)?)
        .with_cookies_from(&browser)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("counts.all", 0);
    app.patch(route!(tasks::update, &other_task)?)
        .with_cookies_from(&browser)
        .json(json!({"revision": 1, "title": "Forged"}))
        .await
        .assert_not_found();
    app.get(route!(note_exports::show, &other_note, "pdf")?)
        .with_cookies_from(&browser)
        .await
        .assert_not_found();
    app.get(route!(note_exports::show, &other_note, "docx")?)
        .with_cookies_from(&browser)
        .await
        .assert_not_found();

    // Recent searches also re-evaluate live visibility.
    let recent = app
        .get(route!(recent_searches::index)?)
        .with_cookies_from(&browser)
        .await;
    recent.assert_ok();
    assert!(
        !recent.text().contains("Board confidential minutes") && !recent.text().contains("Board task"),
        "recent searches must not leak records after scope demotion"
    );

    Ok(())
}
