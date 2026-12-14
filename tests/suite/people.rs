use app::http::handlers::{people, sessions};
use app::models::{Person, PersonKind, Task, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

fn list(query: &str) -> laravel::Result<String> {
    Ok(format!("{}?{query}", route!(people::index)?))
}

async fn named(name: &str) -> laravel::Result<Vec<Person>> {
    Person::query().filter(Person::full_name.eq(name)).get().await
}

#[laravel::test]
async fn people_b03_the_record_carries_the_note_wording_its_mentions_use(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(list("")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has("messages.notes");

    Ok(())
}

#[laravel::test]
async fn a_guest_is_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    app.get(route!(people::index)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(people::store)?)
        .form([("full_name", "Noura Al-Saud")])
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(Person::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn people_b02_the_directory_lists_live_people_by_name(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    Person::factory().named("salem").create().await?;
    Person::factory().named("Amal").create().await?;
    Person::factory().named("Zaid").trashed().create().await?;

    app.get(route!(people::index)?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("people/Index")
        .has_count("people.data", 2)
        .equals("people.data.0.full_name", "Amal")
        .equals("people.data.1.full_name", "salem")
        .equals("people.data.0.kind", "external")
        .equals("filters.view", "all")
        .equals("detail", None::<String>)
        .equals("messages.people.searchList", "Search people");

    Ok(())
}

#[laravel::test]
async fn people_b02_a_card_counts_the_open_and_late_tasks_the_person_owns(app: Application) -> laravel::Result<()> {
    // Pinned to 10:00 UTC, before the 18:00 cutoff after which a task due today is overdue, so the
    // test reads the same "today" whatever the hour it runs at.
    app.travel_to(
        laravel::time::civil::date(2026, 12, 8)
            .at(10, 0, 0, 0)
            .in_tz("UTC")?
            .timestamp(),
    );
    let user = User::factory().create().await?;
    let today = laravel::time::today();
    let owner = Person::factory().named("Amal").assignable().create().await?;
    let other = Person::factory().named("Badr").assignable().create().await?;

    Task::factory().owned_by(&owner).create().await?;
    Task::factory().owned_by(&owner).due(today).create().await?;
    Task::factory()
        .owned_by(&owner)
        .due(today.saturating_sub(1.days()))
        .create()
        .await?;
    Task::factory().owned_by(&owner).completed().create().await?;
    Task::factory().owned_by(&owner).trashed().create().await?;
    // A subtask given to them is work of theirs too: counted, and listed with the task it belongs to.
    let parent = Task::factory().create().await?;
    let subtask = Task::factory().owned_by(&owner).subtask_of(&parent).create().await?;

    app.get(list(&format!("panel={}", owner.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("people.data.0.open_tasks", 4)
        .equals("people.data.0.late_tasks", 1)
        .equals("people.data.1.id", other.id.to_string())
        .equals("people.data.1.open_tasks", 0)
        .equals("detail.open_tasks", 4)
        .equals("detail.late_tasks", 1)
        .equals("detail.completed_tasks", 1)
        .has_count("detail.tasks", 4)
        .equals("detail.tasks.0.band", "overdue")
        .equals("detail.tasks.1.band", "today")
        .equals("detail.tasks.2.band", "nodate")
        .equals("detail.tasks.0.parent", serde_json::Value::Null)
        .equals("detail.tasks.2.id", subtask.id.to_string())
        .equals("detail.tasks.2.parent.id", parent.id.to_string());

    Ok(())
}

#[laravel::test]
async fn people_b01_a_person_needs_only_a_name_and_opens_after_creation(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post(route!(people::store)?)
        .acting_as(&user)
        .form([("full_name", "  نورة العتيبي "), ("notes", " Met at the forum ")])
        .await
        .assert_redirect();

    let person = Person::query().first_or_fail().await?;

    assert_eq!(person.full_name, "نورة العتيبي");
    assert_eq!(person.kind, PersonKind::External);
    assert!(!person.is_assignable);
    assert_eq!(person.created_by, Some(user.id));
    assert_eq!(person.search_text, "نورة العتيبي\n");
    assert_eq!(person.notes.as_deref(), Some("Met at the forum"));

    app.get(list(&format!("panel={}", person.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.id", person.id.to_string())
        .has("detail.created_at")
        .has_count("detail.activity", 0);

    Ok(())
}

#[laravel::test]
async fn people_b01_kind_and_assignment_can_be_chosen_and_a_name_is_required(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post(route!(people::store)?)
        .acting_as(&user)
        .from(&route!(people::index)?)
        .form([("full_name", "  "), ("kind", "internal")])
        .await
        .assert_redirect_back_with_errors(&["full_name"]);
    app.post(route!(people::store)?)
        .acting_as(&user)
        .from(&route!(people::index)?)
        .form([("full_name", "Amal"), ("kind", "partner")])
        .await
        .assert_redirect_back_with_errors(&["kind"]);
    app.post(route!(people::store)?)
        .acting_as(&user)
        .json(json!({"full_name": "Amal", "kind": "internal", "is_assignable": true}))
        .await
        .assert_redirect();

    let person = Person::query().first_or_fail().await?;

    assert_eq!(Person::query().count().await?, 1);
    assert_eq!(person.kind, PersonKind::Internal);
    assert!(person.is_assignable);

    Ok(())
}

#[laravel::test]
async fn people_i01_a_name_already_in_the_directory_asks_before_it_is_used_again(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    Person::factory().named("Amal Hassan").create().await?;
    create!(Person::factory() { full_name: "Old Name" }).await?;
    Person::factory().named("Gone Person").trashed().create().await?;

    app.post(route!(people::store)?)
        .acting_as(&user)
        .from(&route!(people::index)?)
        .form([("full_name", "amal HASSAN")])
        .await
        .assert_redirect_back_with_errors(&["full_name"]);

    // Folded as search is: a hamza or a space around the name does not make a new person.
    Person::factory().named("أحمد العتيبي").create().await?;
    app.post(route!(people::store)?)
        .acting_as(&user)
        .from(&route!(people::index)?)
        .form([("full_name", " احمد العتيبي ")])
        .await
        .assert_redirect_back_with_errors(&["full_name"]);

    assert_eq!(Person::query().count().await?, 4);

    app.post(route!(people::store)?)
        .acting_as(&user)
        .json(json!({"full_name": "amal HASSAN", "confirm_duplicate": true}))
        .await
        .assert_redirect();
    app.post(route!(people::store)?)
        .acting_as(&user)
        .form([("full_name", "Gone Person")])
        .await
        .assert_redirect();

    assert_eq!(named("amal HASSAN").await?.len(), 1);
    assert_eq!(named("Gone Person").await?.len(), 2);

    Ok(())
}
