use app::http::handlers::{people, person_deletions, person_restorations, sessions};
use app::models::{AuditEntry, Person, PersonKind, Task, User};
use laravel::str::Uuid;
use laravel::testing::prelude::*;

const OP: &str = "0195c1f0-0000-7000-8000-000000000001";

async fn reloaded(person: &Person) -> laravel::Result<Person> {
    Person::query().filter(Person::id.eq(person.id)).first_or_fail().await
}

async fn audited(person: &Person) -> laravel::Result<Vec<String>> {
    let entries = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(person.id))
        .order_by(AuditEntry::id)
        .get()
        .await?;

    Ok(entries.into_iter().map(|entry| entry.action).collect())
}

#[laravel::test]
async fn a_guest_cannot_change_a_person(app: Application) -> laravel::Result<()> {
    let person = Person::factory().create().await?;

    app.patch(route!(people::update, &person)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(route!(people::destroy, &person)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(person_restorations::store, &person)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(person_deletions::store)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(reloaded(&person).await?.revision, 1);

    Ok(())
}

#[laravel::test]
async fn people_b12_a_save_writes_only_the_fields_it_carries(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let person = Person::factory().named("Amal").create().await?;

    app.patch(route!(people::update, &person)?)
        .acting_as(&user)
        .from(&route!(people::index)?)
        .json(json!({"revision": 1, "organization": " Enan ", "email": "amal@enan.test", "kind": "internal"}))
        .await
        .assert_redirect_to(route!(people::index)?);
    app.patch(route!(people::update, &person)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "full_name": "Amal Hassan", "email": null, "is_assignable": true}))
        .await
        .assert_redirect();

    let saved = reloaded(&person).await?;

    assert_eq!(saved.full_name, "Amal Hassan");
    assert_eq!(saved.organization.as_deref(), Some("Enan"));
    assert_eq!(saved.email, None);
    assert_eq!(saved.kind, PersonKind::Internal);
    assert!(saved.is_assignable);
    assert_eq!(saved.revision, 3);
    assert_eq!(saved.updated_by, Some(user.id));
    assert_eq!(saved.search_text, "amal hassan\nenan");
    // History names what each save changed, not only that something was edited. Entries written
    // in one transaction share a moment, so they are compared without their order.
    let mut actions = audited(&person).await?;
    actions.sort();

    assert_eq!(
        actions,
        [
            "person.assignment_changed",
            "person.email_changed",
            "person.email_changed",
            "person.kind_changed",
            "person.name_changed",
            "person.organization_changed",
        ]
    );

    // A save that changes nothing is not an edit, and History does not say it was one.
    app.patch(route!(people::update, &person)?)
        .acting_as(&user)
        .json(json!({"revision": 3, "email": null, "is_assignable": true}))
        .await
        .assert_redirect();

    assert_eq!(audited(&person).await?.len(), 6);
    assert_eq!(reloaded(&person).await?.revision, 3);

    Ok(())
}

#[laravel::test]
async fn people_b12_an_empty_name_a_bad_address_and_a_stale_revision_are_refused(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let person = Person::factory().named("Amal").create().await?;
    let save = |body: serde_json::Value| {
        app.patch(route!(people::update, &person).unwrap())
            .acting_as(&user)
            .from(&route!(people::index).unwrap())
            .json(body)
    };

    save(json!({"revision": 1, "full_name": " "}))
        .await
        .assert_invalid(&["full_name"]);
    save(json!({"revision": 1, "email": "not an address"}))
        .await
        .assert_invalid(&["email"]);
    save(json!({"full_name": "Amal H"})).await.assert_invalid(&["revision"]);
    save(json!({"revision": 1, "phone": "0500000000"}))
        .await
        .assert_redirect();
    save(json!({"revision": 1, "phone": "0511111111"}))
        .await
        .assert_invalid(&["revision"]);

    let saved = reloaded(&person).await?;

    assert_eq!(saved.full_name, "Amal");
    assert_eq!(saved.phone.as_deref(), Some("0500000000"));
    assert_eq!(saved.revision, 2);

    Ok(())
}

#[laravel::test]
async fn people_b10_tags_keep_their_first_spelling_and_stop_at_five(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let person = Person::factory().create().await?;
    let six: Vec<String> = (0..6).map(|index| format!("tag {index}")).collect();

    app.patch(route!(people::update, &person)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "tags": ["Board", " finance ", "board"]}))
        .await
        .assert_redirect();
    app.patch(route!(people::update, &person)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "tags": six}))
        .await
        .assert_invalid(&["tags"]);

    assert_eq!(reloaded(&person).await?.tags.0, ["Board", "finance"]);

    app.patch(route!(people::update, &person)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "tags": []}))
        .await
        .assert_redirect();

    assert!(reloaded(&person).await?.tags.0.is_empty());

    Ok(())
}

#[laravel::test]
async fn people_b15_a_mark_saves_its_hue_and_letters_and_refuses_ones_out_of_range(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let person = Person::factory().create().await?;

    assert_eq!(person.color_hue, None);

    app.patch(route!(people::update, &person)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "color_hue": 210, "initials": "NA"}))
        .await
        .assert_redirect();
    app.patch(route!(people::update, &person)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "color_hue": 360, "initials": "NAA"}))
        .await
        .assert_invalid(&["color_hue", "initials"]);

    let saved = reloaded(&person).await?;

    assert_eq!(saved.color_hue, Some(210));
    assert_eq!(saved.initials.as_deref(), Some("NA"));

    Ok(())
}

#[laravel::test]
async fn people_b07_delete_moves_the_person_to_the_trash_and_undo_brings_them_back(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let person = Person::factory().assignable().create().await?;
    let task = Task::factory().owned_by(&person).create().await?;
    let trash = format!("{}?view=trash&panel={}", route!(people::index)?, person.id);

    app.delete(route!(people::destroy, &person)?)
        .acting_as(&user)
        .from(&route!(people::index)?)
        .json(json!({"revision": 9, "op": OP}))
        .await
        .assert_invalid(&["revision"]);
    app.delete(route!(people::destroy, &person)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect();

    app.get(&trash)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("counts.trash", 1)
        .equals("counts.all", 0)
        .equals("detail.deleted_op_id", OP)
        .equals("detail.can_comment", false);
    // PEOPLE-I05: the task keeps its owner while they are in the trash.
    assert_eq!(
        Task::query()
            .filter(Task::id.eq(task.id))
            .first_or_fail()
            .await?
            .owner_id,
        Some(person.id)
    );

    app.post(route!(person_restorations::store, &person)?)
        .acting_as(&user)
        .from(&trash)
        .json(json!({"revision": 2, "op": "0195c1f0-0000-7000-8000-000000000002"}))
        .await
        .assert_invalid(&["revision"]);
    app.post(route!(person_restorations::store, &person)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "op": OP}))
        .await
        .assert_redirect();

    let restored = reloaded(&person).await?;

    assert_eq!(restored.deleted_at, None);
    assert_eq!(restored.deleted_op_id, None);
    assert_eq!(restored.revision, 3);
    assert_eq!(audited(&person).await?, ["person.deleted", "person.restored"]);

    Ok(())
}

#[laravel::test]
async fn ep_b21_a_bulk_delete_trashes_the_chosen_people_and_undo_restores_exactly_them(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = Person::factory().create().await?;
    let second = Person::factory().create().await?;
    let kept = Person::factory().create().await?;
    let earlier = Person::factory().trashed().create().await?;

    app.post(route!(person_deletions::store)?)
        .acting_as(&user)
        .from(&route!(people::index)?)
        .form([("op", OP)])
        .await
        .assert_redirect_back_with_errors(&["ids"]);
    app.post(route!(person_deletions::store)?)
        .acting_as(&user)
        .json(json!({"op": OP, "ids": [first.id, second.id, earlier.id]}))
        .await
        .assert_redirect();
    // The same request arriving twice audits nothing more.
    app.post(route!(person_deletions::store)?)
        .acting_as(&user)
        .json(json!({"op": OP, "ids": [first.id, second.id, earlier.id]}))
        .await
        .assert_redirect();

    assert!(reloaded(&first).await?.deleted_at.is_some());
    assert_eq!(reloaded(&second).await?.deleted_op_id, Some(OP.parse::<Uuid>()?));
    assert_eq!(reloaded(&kept).await?.deleted_at, None);
    assert_eq!(audited(&first).await?, ["person.deleted"]);

    app.delete(route!(person_deletions::destroy, OP.parse::<Uuid>()?)?)
        .acting_as(&user)
        .json(json!({}))
        .await
        .assert_redirect();

    assert_eq!(reloaded(&first).await?.deleted_at, None);
    assert_eq!(reloaded(&second).await?.deleted_at, None);
    assert!(reloaded(&earlier).await?.deleted_at.is_some());
    assert_eq!(audited(&second).await?, ["person.deleted", "person.restored"]);

    Ok(())
}
