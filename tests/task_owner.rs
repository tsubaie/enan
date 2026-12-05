use app::http::handlers::tasks;
use app::models::{AuditEntry, Person, Task, User};
use laravel::testing::prelude::*;

fn list(query: &str) -> laravel::Result<String> {
    Ok(format!("{}?view=all&{query}", route!(tasks::index)?))
}

async fn owner_of(task: &Task) -> laravel::Result<Option<laravel::str::Uuid>> {
    Ok(Task::query()
        .filter(Task::id.eq(task.id))
        .first_or_fail()
        .await?
        .owner_id)
}

#[laravel::test]
async fn tasks_b10_a_task_is_given_to_an_assignable_person_and_taken_back(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let owner = Person::factory().named("Amal Hassan").assignable().create().await?;
    let task = Task::factory().create().await?;

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "owner_id": owner.id}))
        .await
        .assert_redirect();

    assert_eq!(owner_of(&task).await?, Some(owner.id));
    app.get(list(&format!("panel={}", task.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("tasks.data.0.owner.name", "Amal Hassan")
        .equals("tasks.data.0.owner.full_name", "Amal Hassan")
        .equals("tasks.data.0.owner.color_hue", None::<i64>)
        .equals("tasks.data.0.owner.deleted", false)
        .equals("detail.owner.id", owner.id.to_string())
        .has_count("assignees", 1)
        .equals("assignees.0.name", "Amal Hassan");

    app.patch(route!(tasks::update, &task)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "owner_id": null}))
        .await
        .assert_redirect();

    assert_eq!(owner_of(&task).await?, None);
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::subject_id.eq(task.id) & AuditEntry::action.eq("task.owner_changed"))
            .count()
            .await?,
        2
    );

    Ok(())
}

#[laravel::test]
async fn tasks_b10_only_a_live_assignable_person_can_be_given_a_task(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let outsider = Person::factory().create().await?;
    let gone = Person::factory().assignable().trashed().create().await?;
    let owner = Person::factory().assignable().create().await?;
    let task = Task::factory().create().await?;

    for person in [&outsider, &gone] {
        app.patch(route!(tasks::update, &task)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .json(json!({"revision": 1, "owner_id": person.id}))
            .await
            .assert_invalid(&["owner_id"]);
        app.post(route!(tasks::store)?)
            .acting_as(&user)
            .from(&route!(tasks::index)?)
            .json(json!({"title": "Call the bank", "owner_id": person.id}))
            .await
            .assert_invalid(&["owner_id"]);
    }

    assert_eq!(owner_of(&task).await?, None);
    assert_eq!(Task::query().count().await?, 1);

    app.post(route!(tasks::store)?)
        .acting_as(&user)
        .json(json!({"title": "Call the bank", "owner_id": owner.id}))
        .await
        .assert_redirect();

    assert_eq!(Task::query().filter(Task::owner_id.eq(owner.id)).count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn tasks_b05_the_owner_facet_narrows_the_rows_and_the_counts(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let owner = Person::factory().assignable().create().await?;
    let owned = Task::factory().owned_by(&owner).create().await?;

    Task::factory().create().await?;

    app.get(list(&format!("owner={}", owner.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 1)
        .equals("tasks.data.0.id", owned.id.to_string())
        .equals("counts.all", 1)
        .equals("filters.owner", owner.id.to_string());
    app.get(list("owner=nobody")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 2);

    Ok(())
}

#[laravel::test]
async fn people_i05_a_task_keeps_an_owner_who_is_in_the_trash(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let owner = Person::factory().named("Amal").assignable().trashed().create().await?;

    Task::factory().owned_by(&owner).create().await?;

    app.get(list("")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("tasks.data.0.owner.name", "Amal")
        .equals("tasks.data.0.owner.deleted", true)
        .has_count("assignees", 0);

    Ok(())
}

#[laravel::test]
async fn tasks_b10_a_subtask_is_given_to_a_person_and_a_day_and_the_record_says_so(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let owner = Person::factory().named("Amal Hassan").assignable().create().await?;
    let parent = Task::factory().create().await?;
    let subtask = Task::factory().subtask_of(&parent).create().await?;

    app.patch(route!(tasks::update, &subtask)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "owner_id": owner.id, "due_date": "2026-12-20"}))
        .await
        .assert_redirect();

    app.get(list(&format!("panel={}", parent.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.subtasks.0.owner.name", "Amal Hassan")
        .equals("detail.subtasks.0.due_date", "2026-12-20");
    // TASKS-B05: their tasks include the one that holds their subtask.
    app.get(list(&format!("owner={}", owner.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("tasks.data", 1)
        .equals("tasks.data.0.id", parent.id.to_string());

    Ok(())
}
