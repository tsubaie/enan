use app::http::handlers::{committee_orders, committee_restorations, committees, sessions};
use app::models::{AuditEntry, Committee, CommitteeScope, CommitteeStatus, Note, Task, User};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const OP: &str = "0195c1f0-0000-7000-8000-000000000001";

fn list(query: &str) -> laravel::Result<String> {
    Ok(format!("{}?{query}", route!(committees::index)?))
}

async fn reloaded(committee: &Committee) -> laravel::Result<Committee> {
    Committee::query()
        .filter(Committee::id.eq(committee.id))
        .first_or_fail()
        .await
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
async fn a_guest_is_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    let committee = Committee::factory().create().await?;

    app.get(route!(committees::index)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(committees::store)?)
        .form([("name", "Audit Committee")])
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.patch(route!(committees::update, &committee)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(route!(committees::destroy, &committee)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(committee_restorations::store, &committee)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.put(route!(committee_orders::update)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(Committee::query().count().await?, 1);
    assert_eq!(reloaded(&committee).await?.revision, 1);

    Ok(())
}

#[laravel::test]
async fn comm_b01_a_committee_is_made_from_a_name_internal_and_active(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post(route!(committees::store)?)
        .acting_as(&user)
        .form([("name", " Audit Committee "), ("ownership", "Board")])
        .await
        .assert_redirect();

    let committee = Committee::query().first_or_fail().await?;

    assert_eq!(committee.name, "Audit Committee");
    assert_eq!(committee.ownership.as_deref(), Some("Board"));
    assert_eq!(committee.scope, CommitteeScope::Internal);
    assert_eq!(committee.status, CommitteeStatus::Active);
    assert_eq!(committee.created_by, Some(user.id));
    assert_eq!(committee.search_text, "audit committee\nboard");

    app.post(route!(committees::store)?)
        .acting_as(&user)
        .form([("name", "Second"), ("scope", "external")])
        .await
        .assert_redirect();

    let second = Committee::query()
        .filter(Committee::name.eq("Second"))
        .first_or_fail()
        .await?;

    assert_eq!(second.scope, CommitteeScope::External);
    assert_eq!(second.sort_order, committee.sort_order + 1);

    Ok(())
}

#[laravel::test]
async fn comm_b01_a_committee_without_a_name_or_with_an_unknown_scope_is_refused(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let create = |fields: &'static [(&'static str, &'static str)]| {
        app.post(route!(committees::store).unwrap())
            .acting_as(&user)
            .from(&route!(committees::index).unwrap())
            .form(fields)
    };

    create(&[("name", " ")])
        .await
        .assert_redirect_back_with_errors(&["name"]);
    create(&[("name", "Audit"), ("scope", "regional")])
        .await
        .assert_redirect_back_with_errors(&["scope"]);

    assert_eq!(Committee::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn comm_i01_a_name_is_unique_among_live_committees_whatever_its_case(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let audit = Committee::factory().named("Audit").create().await?;
    let risk = Committee::factory().named("Risk").create().await?;
    Committee::factory().named("Legacy").trashed().create().await?;

    app.post(route!(committees::store)?)
        .acting_as(&user)
        .from(&route!(committees::index)?)
        .form([("name", "AUDIT")])
        .await
        .assert_redirect_back_with_errors(&["name"]);
    // COMM-A04: the same refusal on a rename.
    app.patch(route!(committees::update, &risk)?)
        .acting_as(&user)
        .from(&route!(committees::index)?)
        .json(json!({"revision": 1, "name": "audit"}))
        .await
        .assert_invalid(&["name"]);
    // A name only the trash holds is free.
    app.post(route!(committees::store)?)
        .acting_as(&user)
        .form([("name", "Legacy")])
        .await
        .assert_redirect();
    // A committee keeps its own name through a save.
    app.patch(route!(committees::update, &audit)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "name": "Audit", "ownership": "Board"}))
        .await
        .assert_redirect();

    assert_eq!(Committee::query().filter(Committee::live()).count().await?, 3);
    assert_eq!(reloaded(&risk).await?.name, "Risk");

    Ok(())
}

#[laravel::test]
async fn comm_b02_the_list_groups_internal_first_and_orders_by_name(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    Committee::factory().named("Zakat").create().await?;
    Committee::factory().named("audit").create().await?;
    Committee::factory().named("Alliance").external().create().await?;
    Committee::factory().named("Old").archived().create().await?;
    Committee::factory().named("Gone").trashed().create().await?;

    app.get(route!(committees::index)?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("committees/Index")
        .has_count("committees.data", 3)
        .equals("committees.data.0.name", "audit")
        .equals("committees.data.1.name", "Zakat")
        .equals("committees.data.2.name", "Alliance")
        .equals("committees.data.2.scope", "external")
        .equals("filters.view", "active")
        .equals("counts.all", 4)
        .equals("counts.active", 3)
        .equals("counts.archived", 1)
        .equals("counts.trash", 1)
        .equals("detail", None::<String>)
        .equals("messages.committees.searchList", "Search committees");

    app.get(list("view=archived")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("committees.data", 1)
        .equals("committees.data.0.name", "Old");
    app.get(list("view=trash")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("committees.data", 1)
        .equals("committees.data.0.name", "Gone");
    app.get(list("view=all&scope=external")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("committees.data", 1)
        .equals("committees.data.0.name", "Alliance");

    Ok(())
}

#[laravel::test]
async fn comm_b02_search_reads_the_name_the_description_and_the_ownership(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    for (name, ownership) in [("Audit", "Board"), ("Risk", "Chief executive")] {
        app.post(route!(committees::store)?)
            .acting_as(&user)
            .form([
                ("name", name),
                ("ownership", ownership),
                ("description", "Meets monthly"),
            ])
            .await
            .assert_redirect();
    }

    app.get(list("q=BOARD")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("committees.data", 1)
        .equals("committees.data.0.name", "Audit");
    app.get(list("q=monthly")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("committees.data", 2);
    // An unknown view falls back to the default one.
    app.get(list("view=nonsense")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("filters.view", "active");

    Ok(())
}

#[laravel::test]
async fn comm_b05_a_card_counts_the_live_top_level_tasks_and_dates_the_last_note(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let today = laravel::time::today();
    let committee = Committee::factory().named("Audit").create().await?;
    let idle = Committee::factory().named("Risk").create().await?;

    Task::factory().of_committee(&committee).create().await?;
    Task::factory().of_committee(&committee).due(today).create().await?;
    Task::factory()
        .of_committee(&committee)
        .due(today.saturating_sub(1.days()))
        .create()
        .await?;
    Task::factory().of_committee(&committee).completed().create().await?;
    Task::factory().of_committee(&committee).trashed().create().await?;
    // A subtask is a line of its task, not work of the committee's own.
    let parent = Task::factory().create().await?;
    Task::factory()
        .of_committee(&committee)
        .subtask_of(&parent)
        .create()
        .await?;
    Note::factory()
        .of_committee(&committee)
        .dated(today.saturating_sub(3.days()))
        .create()
        .await?;
    // An archived note is in neither the tab nor the Notes list, so the link's count leaves it out.
    Note::factory()
        .of_committee(&committee)
        .dated(today.saturating_sub(20.days()))
        .archived()
        .create()
        .await?;
    Note::factory()
        .of_committee(&committee)
        .dated(today.saturating_sub(9.days()))
        .create()
        .await?;
    Note::factory()
        .of_committee(&committee)
        .dated(today)
        .trashed()
        .create()
        .await?;

    app.get(list(&format!("panel={}", committee.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("committees.data.0.stats.open", 3)
        .equals("committees.data.0.stats.completed", 1)
        .equals("committees.data.0.stats.overdue", 1)
        .equals("committees.data.0.stats.today", 1)
        .equals(
            "committees.data.0.last_note_date",
            today.saturating_sub(3.days()).to_string(),
        )
        .equals("committees.data.1.id", idle.id.to_string())
        .equals("committees.data.1.stats.open", 0)
        .equals("committees.data.1.last_note_date", None::<String>)
        .equals("counts.open", 1)
        .equals("counts.overdue", 1)
        .equals("counts.today", 1)
        .equals("counts.completed", 1)
        .equals("detail.stats.open", 3)
        .equals("detail.stats.overdue", 1)
        .has_count("detail.tasks", 3)
        .has_count("detail.notes", 2)
        .equals("detail.note_count", 2);

    app.get(list("view=overdue")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("committees.data", 1)
        .equals("committees.data.0.name", "Audit");
    app.get(list("sort=open_tasks")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("committees.data.0.name", "Audit");

    Ok(())
}

#[laravel::test]
async fn comm_b03_a_save_writes_only_the_fields_it_carries_and_names_them_in_history(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;

    app.patch(route!(committees::update, &committee)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "ownership": " Board ", "scope": "external", "description": "Meets monthly"}))
        .await
        .assert_redirect();
    app.patch(route!(committees::update, &committee)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "name": "Audit and Risk", "ownership": null}))
        .await
        .assert_redirect();

    let saved = reloaded(&committee).await?;

    assert_eq!(saved.name, "Audit and Risk");
    assert_eq!(saved.ownership, None);
    assert_eq!(saved.scope, CommitteeScope::External);
    assert_eq!(saved.revision, 3);
    assert_eq!(saved.updated_by, Some(user.id));
    assert_eq!(saved.search_text, "audit and risk\nmeets monthly");

    let mut actions = audited(&committee).await?;
    actions.sort();

    assert_eq!(
        actions,
        [
            "committee.description_changed",
            "committee.name_changed",
            "committee.ownership_changed",
            "committee.ownership_changed",
            "committee.scope_changed",
        ]
    );

    // A save that changes nothing is not an edit.
    app.patch(route!(committees::update, &committee)?)
        .acting_as(&user)
        .json(json!({"revision": 3, "scope": "external"}))
        .await
        .assert_redirect();

    assert_eq!(reloaded(&committee).await?.revision, 3);

    Ok(())
}

#[laravel::test]
async fn comm_b03_an_empty_name_and_a_stale_revision_are_refused(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;
    let save = |body: serde_json::Value| {
        app.patch(route!(committees::update, &committee).unwrap())
            .acting_as(&user)
            .from(&route!(committees::index).unwrap())
            .json(body)
    };

    save(json!({"revision": 1, "name": " "}))
        .await
        .assert_invalid(&["name"]);
    save(json!({"name": "Audit 2"})).await.assert_invalid(&["revision"]);
    save(json!({"revision": 1, "status": "paused"}))
        .await
        .assert_invalid(&["status"]);
    save(json!({"revision": 7, "name": "Audit 2"}))
        .await
        .assert_invalid(&["revision"]);

    assert_eq!(reloaded(&committee).await?.name, "Audit");

    Ok(())
}

#[laravel::test]
async fn comm_i02_archiving_leaves_the_linked_work_as_it_was(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;
    let task = Task::factory().of_committee(&committee).create().await?;
    let note = Note::factory().of_committee(&committee).create().await?;

    app.patch(route!(committees::update, &committee)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "status": "archived"}))
        .await
        .assert_redirect();

    assert_eq!(reloaded(&committee).await?.status, CommitteeStatus::Archived);
    assert_eq!(audited(&committee).await?, ["committee.archived"]);

    let task = Task::query().filter(Task::id.eq(task.id)).first_or_fail().await?;
    let note = Note::query().filter(Note::id.eq(note.id)).first_or_fail().await?;

    assert_eq!((task.committee_id, task.revision), (Some(committee.id), 1));
    assert_eq!((note.committee_id, note.revision), (Some(committee.id), 1));

    // COMM-A03: gone from Active, listed under Archived.
    app.get(route!(committees::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("committees.data", 0)
        .equals("counts.archived", 1);

    app.patch(route!(committees::update, &committee)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "status": "active"}))
        .await
        .assert_redirect();

    assert_eq!(
        audited(&committee).await?,
        ["committee.archived", "committee.unarchived"]
    );

    Ok(())
}

#[laravel::test]
async fn comm_i03_the_trash_keeps_the_committee_on_its_work_and_a_restore_puts_it_back(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;
    let task = Task::factory().of_committee(&committee).create().await?;

    app.delete(route!(committees::destroy, &committee)?)
        .acting_as(&user)
        .from(&route!(committees::index)?)
        .json(json!({"revision": 3, "op": OP}))
        .await
        .assert_invalid(&["revision"]);
    app.delete(route!(committees::destroy, &committee)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect();

    let deleted = reloaded(&committee).await?;

    assert!(deleted.deleted_at.is_some());
    assert_eq!(deleted.deleted_op_id.map(|op| op.to_string()).as_deref(), Some(OP));
    assert_eq!(
        Task::query()
            .filter(Task::id.eq(task.id))
            .first_or_fail()
            .await?
            .committee_id,
        Some(committee.id)
    );

    app.post(route!(committee_restorations::store, &committee)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "op": OP}))
        .await
        .assert_redirect();

    let restored = reloaded(&committee).await?;

    assert_eq!(restored.deleted_at, None);
    assert_eq!(restored.deleted_op_id, None);
    assert_eq!(audited(&committee).await?, ["committee.deleted", "committee.restored"]);

    Ok(())
}

#[laravel::test]
async fn comm_i01_a_committee_whose_name_was_taken_stays_in_the_trash(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let gone = Committee::factory().named("Audit").trashed().create().await?;
    Committee::factory().named("audit").create().await?;
    let op = gone.deleted_op_id.unwrap_or_default();

    app.post(route!(committee_restorations::store, &gone)?)
        .acting_as(&user)
        .from(&route!(committees::index)?)
        .json(json!({"revision": 1, "op": op}))
        .await
        .assert_invalid(&["name"]);

    assert!(reloaded(&gone).await?.deleted_at.is_some());

    Ok(())
}

#[laravel::test]
async fn comm_b04_the_committees_named_take_the_places_they_held_in_the_new_order(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = Committee::factory().named("First").at(0).create().await?;
    let archived = Committee::factory().named("Archived").archived().at(1).create().await?;
    let second = Committee::factory().named("Second").at(2).create().await?;
    let third = Committee::factory().named("Third").at(3).create().await?;

    app.put(route!(committee_orders::update)?)
        .acting_as(&user)
        .json(json!({"ids": [third.id, first.id, second.id]}))
        .await
        .assert_redirect();

    assert_eq!(reloaded(&third).await?.sort_order, 0);
    assert_eq!(reloaded(&archived).await?.sort_order, 1);
    assert_eq!(reloaded(&first).await?.sort_order, 2);
    assert_eq!(reloaded(&second).await?.sort_order, 3);
    assert_eq!(audited(&third).await?, ["committee.reordered"]);
    assert_eq!(audited(&archived).await?.len(), 0);

    app.get(list("view=all&sort=manual")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("committees.data.0.name", "Third")
        .equals("committees.data.1.name", "Archived")
        .equals("committees.data.2.name", "First");

    Ok(())
}

#[laravel::test]
async fn comm_b04_an_order_that_repeats_or_names_a_committee_in_the_trash_is_refused(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = Committee::factory().at(0).create().await?;
    let gone = Committee::factory().at(1).trashed().create().await?;
    let order = |body: serde_json::Value| {
        app.put(route!(committee_orders::update).unwrap())
            .acting_as(&user)
            .from(&route!(committees::index).unwrap())
            .json(body)
    };

    order(json!({"ids": []})).await.assert_invalid(&["ids"]);
    order(json!({"ids": [first.id, first.id]}))
        .await
        .assert_invalid(&["ids"]);
    order(json!({"ids": [gone.id, first.id]}))
        .await
        .assert_invalid(&["ids"]);

    assert_eq!(reloaded(&first).await?.sort_order, 0);

    Ok(())
}

#[laravel::test]
async fn comm_a05_activity_lists_what_was_done_to_the_committee_and_its_work(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;
    Task::factory().of_committee(&committee).create().await?;
    // Work of another committee is not this one's history.
    let other = Committee::factory().named("Risk").create().await?;
    Task::factory().of_committee(&other).create().await?;

    app.patch(route!(committees::update, &committee)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "status": "archived"}))
        .await
        .assert_redirect();

    app.get(list(&format!("view=all&panel={}", committee.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("detail.linked_activity", 3)
        .equals("detail.linked_activity.0.action", "committee.archived")
        .equals("detail.linked_activity.0.kind", "committee")
        .equals("detail.linked_activity.1.action", "task.created")
        .equals("detail.linked_activity.2.action", "committee.created")
        .has_count("detail.activity", 1);

    Ok(())
}
