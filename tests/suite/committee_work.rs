use app::http::handlers::{committee_tasks, notes, sessions, task_groups, tasks};
use app::models::{AuditEntry, Committee, Note, Task, User};
use laravel::testing::prelude::*;

async fn task(id: laravel::str::Uuid) -> laravel::Result<Task> {
    Task::query().filter(Task::id.eq(id)).first_or_fail().await
}

async fn note(id: laravel::str::Uuid) -> laravel::Result<Note> {
    Note::query().filter(Note::id.eq(id)).first_or_fail().await
}

#[laravel::test]
async fn comm_a01_a_task_made_in_a_committee_names_it_in_tasks(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;
    let committee_id = committee.id.to_string();

    app.post(route!(tasks::store)?)
        .acting_as(&user)
        .form([("title", "Review the charter"), ("committee_id", committee_id.as_str())])
        .await
        .assert_redirect();

    let made = Task::query().first_or_fail().await?;

    assert_eq!(made.committee_id, Some(committee.id));
    // The picker left on "No committee" posts an empty value.
    app.post(route!(tasks::store)?)
        .acting_as(&user)
        .form([("title", "Loose end"), ("committee_id", "")])
        .await
        .assert_redirect();
    app.post(route!(notes::store)?)
        .acting_as(&user)
        .form([("title", "Loose note"), ("committee_id", "")])
        .await
        .assert_redirect();

    assert_eq!(Task::query().filter(Task::committee_id.is_null()).count().await?, 1);
    assert_eq!(Note::query().filter(Note::committee_id.is_null()).count().await?, 1);
    app.get(format!(
        "{}?view=all&committee={committee_id}&panel={}",
        route!(tasks::index)?,
        made.id
    ))
    .acting_as(&user)
    .await
    .assert_inertia()
    .has_count("tasks.data", 1)
    .equals("tasks.data.0.committee.name", "Audit")
    .equals("tasks.data.0.committee.status", "active")
    .equals("tasks.data.0.committee.deleted", false)
    .equals("detail.committee.id", committee_id.as_str())
    .equals("filters.committee", committee_id.as_str())
    .has_count("committees", 1)
    .equals("committees.0.name", "Audit");

    Ok(())
}

#[laravel::test]
async fn comm_a02_a_task_moves_to_another_committee_and_out_of_any(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let audit = Committee::factory().named("Audit").create().await?;
    let risk = Committee::factory().named("Risk").create().await?;
    let moved = Task::factory().of_committee(&audit).create().await?;

    app.patch(route!(tasks::update, &moved)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "committee_id": risk.id}))
        .await
        .assert_redirect();

    assert_eq!(task(moved.id).await?.committee_id, Some(risk.id));

    app.patch(route!(tasks::update, &moved)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "committee_id": null}))
        .await
        .assert_redirect();

    assert_eq!(task(moved.id).await?.committee_id, None);
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::subject_id.eq(moved.id) & AuditEntry::action.eq("task.committee_changed"))
            .count()
            .await?,
        2
    );

    Ok(())
}

#[laravel::test]
async fn comm_b03_an_archived_or_trashed_committee_takes_no_new_work_and_keeps_its_own(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let archived = Committee::factory().named("Old").archived().create().await?;
    let gone = Committee::factory().named("Gone").trashed().create().await?;
    let held = Task::factory().of_committee(&archived).create().await?;
    let free = Task::factory().create().await?;
    let filed = Note::factory().of_committee(&archived).create().await?;
    let loose = Note::factory().create().await?;
    let archived_id = archived.id.to_string();

    app.post(route!(tasks::store)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .form([("title", "New work"), ("committee_id", archived_id.as_str())])
        .await
        .assert_redirect_back_with_errors(&["committee_id"]);
    app.post(route!(notes::store)?)
        .acting_as(&user)
        .from(&route!(notes::index)?)
        .form([("title", "New note"), ("committee_id", archived_id.as_str())])
        .await
        .assert_redirect_back_with_errors(&["committee_id"]);
    app.patch(route!(tasks::update, &free)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "committee_id": gone.id}))
        .await
        .assert_invalid(&["committee_id"]);
    app.patch(route!(notes::update, &loose)?)
        .acting_as(&user)
        .from(&route!(notes::index)?)
        .json(json!({"revision": 1, "committee_id": archived.id}))
        .await
        .assert_invalid(&["committee_id"]);
    app.patch(route!(tasks::update, &free)?)
        .acting_as(&user)
        .from(&route!(tasks::index)?)
        .json(json!({"revision": 1, "committee_id": "0195c1f0-0000-7000-8000-00000000dead"}))
        .await
        .assert_invalid(&["committee_id"]);

    assert_eq!(task(free.id).await?.committee_id, None);
    assert_eq!(note(loose.id).await?.committee_id, None);
    assert_eq!(Task::query().count().await?, 2);

    // The work it already holds stays editable, and may say again whose it is.
    app.patch(route!(tasks::update, &held)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "title": "Still editable", "committee_id": archived.id}))
        .await
        .assert_redirect();
    app.patch(route!(notes::update, &filed)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "title": "Still editable"}))
        .await
        .assert_redirect();

    assert_eq!(task(held.id).await?.title, "Still editable");
    assert_eq!(note(filed.id).await?.committee_id, Some(archived.id));

    // The picker offers active committees; the row still names the archived one.
    app.get(format!("{}?view=all", route!(tasks::index)?))
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("committees", 0);
    // The list narrowed to the archived committee names it in the filter.
    app.get(format!("{}?view=all&committee={}", route!(tasks::index)?, archived.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("committees.0.status", "archived");

    Ok(())
}

#[laravel::test]
async fn comm_b03_a_note_is_filed_under_a_committee_and_the_notes_list_narrows_to_it(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let committee = Committee::factory().named("Audit").create().await?;
    let filed = Note::factory().titled("Minutes").create().await?;
    Note::factory().titled("Elsewhere").create().await?;

    app.patch(route!(notes::update, &filed)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "committee_id": committee.id}))
        .await
        .assert_redirect();

    assert_eq!(note(filed.id).await?.committee_id, Some(committee.id));
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::subject_id.eq(filed.id) & AuditEntry::action.eq("note.committee_changed"))
            .count()
            .await?,
        1
    );

    app.get(format!(
        "{}?committee={}&panel={}",
        route!(notes::index)?,
        committee.id,
        filed.id
    ))
    .acting_as(&user)
    .await
    .assert_inertia()
    .has_count("notes.data", 1)
    .equals("notes.data.0.title", "Minutes")
    .equals("notes.data.0.committee.name", "Audit")
    .equals("detail.committee.name", "Audit")
    .has_count("committees", 1);

    Ok(())
}

#[laravel::test]
async fn tasks_b09_a_group_keeps_the_committee_its_tasks_share(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let audit = Committee::factory().named("Audit").create().await?;
    let a = Task::factory().of_committee(&audit).create().await?;
    let b = Task::factory().of_committee(&audit).create().await?;
    let c = Task::factory().of_committee(&audit).create().await?;
    let loose = Task::factory().create().await?;

    app.post(route!(task_groups::store)?)
        .acting_as(&user)
        .json(json!({"title": "Shared", "ids": [a.id, b.id]}))
        .await
        .assert_redirect();
    app.post(route!(task_groups::store)?)
        .acting_as(&user)
        .json(json!({"title": "Mixed", "ids": [c.id, loose.id]}))
        .await
        .assert_redirect();

    let parent = |title: &'static str| Task::query().filter(Task::title.eq(title)).first_or_fail();

    assert_eq!(parent("Shared").await?.committee_id, Some(audit.id));
    assert_eq!(parent("Mixed").await?.committee_id, None);

    Ok(())
}

#[laravel::test]
async fn comm_b03_a_task_can_be_added_directly_from_an_active_committee(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let active = Committee::factory().named("Audit").create().await?;
    let archived = Committee::factory().named("Old").archived().create().await?;
    let trashed = Committee::factory().named("Gone").trashed().create().await?;

    app.post(route!(committee_tasks::store, &active)?)
        .form([("title", "Prepare agenda")])
        .await
        .assert_redirect_to(route!(sessions::create)?);

    app.post(route!(committee_tasks::store, &active)?)
        .acting_as(&user)
        .form([("title", " ")])
        .await
        .assert_invalid(&["title"]);

    for closed in [&archived, &trashed] {
        app.post(route!(committee_tasks::store, closed)?)
            .acting_as(&user)
            .form([("title", "Too late")])
            .await
            .assert_invalid(&["title"]);
    }

    app.post(route!(committee_tasks::store, &active)?)
        .acting_as(&user)
        .from("/")
        .form([("title", "Prepare agenda")])
        .await
        .assert_redirect_back_without_errors();

    let added = Task::query()
        .filter(Task::title.eq("Prepare agenda"))
        .first_or_fail()
        .await?;

    assert_eq!(added.committee_id, Some(active.id));
    assert_eq!(added.created_by, Some(user.id));
    assert_eq!(Task::query().count().await?, 1);

    Ok(())
}
