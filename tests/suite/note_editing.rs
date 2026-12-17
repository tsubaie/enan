use app::http::handlers::{
    note_archives, note_bulk_archives, note_bulk_tags, note_checklist_items, note_deletions, note_restorations, notes,
    sessions,
};
use app::models::{AuditEntry, Note, NoteType, User};
use app::support::markdown;
use laravel::str::Uuid;
use laravel::testing::prelude::*;

const OP: &str = "0195c1f0-0000-7000-8000-000000000001";

async fn reloaded(note: &Note) -> laravel::Result<Note> {
    Note::query().filter(Note::id.eq(note.id)).first_or_fail().await
}

async fn audited(note: &Note) -> laravel::Result<Vec<String>> {
    let mut actions: Vec<String> = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(note.id))
        .order_by(AuditEntry::id)
        .get()
        .await?
        .into_iter()
        .map(|entry| entry.action)
        .collect();
    // Entries written in one transaction share a moment, so they are compared without their order.
    actions.sort();

    Ok(actions)
}

#[laravel::test]
async fn a_guest_cannot_change_a_note(app: Application) -> laravel::Result<()> {
    let note = Note::factory().create().await?;
    let sign_in = route!(sessions::create)?;

    app.patch(route!(notes::update, &note)?)
        .await
        .assert_redirect_to(&sign_in);
    app.delete(route!(notes::destroy, &note)?)
        .await
        .assert_redirect_to(&sign_in);
    app.post(route!(note_restorations::store, &note)?)
        .await
        .assert_redirect_to(&sign_in);
    app.post(route!(note_archives::store, &note)?)
        .await
        .assert_redirect_to(&sign_in);
    app.delete(route!(note_archives::destroy, &note)?)
        .await
        .assert_redirect_to(&sign_in);
    app.patch(route!(note_checklist_items::update, (note.id, 0))?)
        .await
        .assert_redirect_to(&sign_in);
    app.post(route!(note_deletions::store)?)
        .await
        .assert_redirect_to(&sign_in);
    app.post(route!(note_bulk_archives::store)?)
        .await
        .assert_redirect_to(&sign_in);
    app.post(route!(note_bulk_tags::store)?)
        .await
        .assert_redirect_to(&sign_in);

    assert_eq!(reloaded(&note).await?.revision, 1);

    Ok(())
}

#[laravel::test]
async fn notes_b07_a_save_writes_only_the_fields_it_carries_and_history_names_them(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().titled("Draft").create().await?;
    let save = |body: serde_json::Value| {
        app.patch(route!(notes::update, &note).unwrap())
            .acting_as(&user)
            .from(&route!(notes::index).unwrap())
            .json(body)
    };

    save(json!({"revision": 1, "content": "**Agreed** on the budget", "note_type": "one_on_one"}))
        .await
        .assert_redirect();
    save(json!({"revision": 2, "title": "Final", "note_date": "2026-01-05", "note_type": null}))
        .await
        .assert_redirect();
    // A save that changes nothing is not an edit.
    save(json!({"revision": 3, "title": "Final"})).await.assert_redirect();
    save(json!({"revision": 2, "title": "Stale"}))
        .await
        .assert_invalid(&["revision"]);
    save(json!({"revision": 3, "title": " "}))
        .await
        .assert_invalid(&["title"]);
    save(json!({"revision": 3, "note_date": "2026-02-30"}))
        .await
        .assert_invalid(&["note_date"]);

    let saved = reloaded(&note).await?;

    assert_eq!(saved.title, "Final");
    assert_eq!(saved.content.as_deref(), Some("**Agreed** on the budget"));
    assert_eq!(saved.note_type, None);
    assert_eq!(saved.note_date.to_string(), "2026-01-05");
    assert_eq!(saved.revision, 3);
    assert_eq!(saved.search_text, "final\nagreed on the budget\n");
    assert_eq!(
        audited(&note).await?,
        [
            "note.content_changed",
            "note.date_changed",
            "note.title_changed",
            "note.type_changed",
            "note.type_changed",
        ]
    );
    let _ = NoteType::Other;

    Ok(())
}

#[laravel::test]
async fn notes_b23_a_note_saved_on_an_empty_item_keeps_the_gap_that_makes_it_one(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().titled("Agenda").create().await?;
    let save = |revision: i64, content: serde_json::Value| {
        app.patch(route!(notes::update, &note).unwrap())
            .acting_as(&user)
            .json(json!({"revision": revision, "content": content}))
    };

    save(1, json!("- one\n- ")).await.assert_redirect();
    let saved = reloaded(&note).await?.content;
    assert_eq!(saved.as_deref(), Some("- one\n- "));
    // Still an item of the list when it is read.
    assert_eq!(
        markdown::render(saved.as_deref().unwrap_or_default(), &[])
            .matches("<li")
            .count(),
        2
    );

    save(2, json!("\n\nBudget\n- [ ]   \n\n")).await.assert_redirect();
    assert_eq!(reloaded(&note).await?.content.as_deref(), Some("Budget\n- [ ] "));

    // The spaces around anything else still go, and a note of nothing but spaces is empty.
    save(3, json!("  Budget  \n")).await.assert_redirect();
    assert_eq!(reloaded(&note).await?.content.as_deref(), Some("Budget"));
    save(4, json!(" \n ")).await.assert_redirect();
    assert_eq!(reloaded(&note).await?.content, None);

    let created = app
        .post(route!(notes::store)?)
        .acting_as(&user)
        .json(json!({"title": "New", "content": "- "}))
        .await;
    created.assert_redirect();
    let new = Note::query().filter(Note::title.eq("New")).first_or_fail().await?;
    assert_eq!(new.content.as_deref(), Some("- "));

    Ok(())
}

#[laravel::test]
async fn notes_i03_tags_keep_their_first_spelling_and_stop_at_five(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().titled("Tagged").create().await?;
    let six: Vec<String> = (0..6).map(|index| format!("tag {index}")).collect();

    app.patch(route!(notes::update, &note)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "tags": ["Board", " finance ", "board"]}))
        .await
        .assert_redirect();
    app.patch(route!(notes::update, &note)?)
        .acting_as(&user)
        .from(&route!(notes::index)?)
        .json(json!({"revision": 2, "tags": six}))
        .await
        .assert_invalid(&["tags"]);

    let saved = reloaded(&note).await?;

    assert_eq!(saved.tags.0, ["Board", "finance"]);
    assert_eq!(saved.search_text, "tagged\n\nboard finance");

    // A note saved when ten were allowed can lose tags, one at a time, and cannot gain one.
    let full = Note::factory()
        .tagged(&["0", "1", "2", "3", "4", "5", "6"])
        .create()
        .await?;

    app.patch(route!(notes::update, &full)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "tags": ["0", "1", "2", "3", "4", "5", "6", "7"]}))
        .await
        .assert_invalid(&["tags"]);
    app.patch(route!(notes::update, &full)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "tags": ["0", "1", "2", "3", "4", "5"]}))
        .await
        .assert_redirect();

    assert_eq!(reloaded(&full).await?.tags.0.len(), 6);

    Ok(())
}

#[laravel::test]
async fn notes_b25_a_checklist_box_is_ticked_without_opening_the_text(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().create().await?;

    app.patch(route!(notes::update, &note)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "content": "- [ ] first\n- [ ] second"}))
        .await
        .assert_redirect();

    let tick = |index: usize, revision: i64| {
        app.patch(route!(note_checklist_items::update, (note.id, index)).unwrap())
            .acting_as(&user)
            .from(&route!(notes::index).unwrap())
            .json(json!({"revision": revision}))
    };

    tick(1, 2).await.assert_redirect();
    tick(0, 2).await.assert_invalid(&["revision"]);
    tick(2, 3).await.assert_not_found();

    let saved = reloaded(&note).await?;

    assert_eq!(saved.content.as_deref(), Some("- [ ] first\n- [x] second"));
    assert_eq!(saved.revision, 3);

    Ok(())
}

#[laravel::test]
async fn notes_b10_i07_archive_and_trash_are_independent(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().create().await?;
    let from = route!(notes::index)?;

    app.post(route!(note_archives::store, &note)?)
        .acting_as(&user)
        .from(&from)
        .json(json!({"revision": 9}))
        .await
        .assert_invalid(&["revision"]);
    app.post(route!(note_archives::store, &note)?)
        .acting_as(&user)
        .json(json!({"revision": 1}))
        .await
        .assert_redirect();
    app.delete(route!(notes::destroy, &note)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "op": OP}))
        .await
        .assert_redirect();

    assert!(reloaded(&note).await?.deleted_at.is_some());

    app.post(route!(note_restorations::store, &note)?)
        .acting_as(&user)
        .json(json!({"revision": 3, "op": OP}))
        .await
        .assert_redirect();

    let restored = reloaded(&note).await?;

    assert_eq!(restored.deleted_at, None);
    assert!(restored.archived_at.is_some());

    app.delete(route!(note_archives::destroy, &note)?)
        .acting_as(&user)
        .json(json!({"revision": 4}))
        .await
        .assert_redirect();

    assert_eq!(reloaded(&note).await?.archived_at, None);
    assert_eq!(
        audited(&note).await?,
        ["note.archived", "note.deleted", "note.restored", "note.unarchived"]
    );

    Ok(())
}

#[laravel::test]
async fn ep_b21_a_bulk_delete_trashes_the_chosen_notes_and_undo_restores_exactly_them(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = Note::factory().create().await?;
    let kept = Note::factory().create().await?;
    let earlier = Note::factory().trashed().create().await?;

    app.post(route!(note_deletions::store)?)
        .acting_as(&user)
        .from(&route!(notes::index)?)
        .json(json!({"op": OP, "ids": []}))
        .await
        .assert_invalid(&["ids"]);
    app.post(route!(note_deletions::store)?)
        .acting_as(&user)
        .json(json!({"op": OP, "ids": [first.id, earlier.id]}))
        .await
        .assert_redirect();

    assert!(reloaded(&first).await?.deleted_at.is_some());
    assert_eq!(reloaded(&kept).await?.deleted_at, None);

    app.delete(route!(note_deletions::destroy, OP.parse::<Uuid>()?)?)
        .acting_as(&user)
        .json(json!({}))
        .await
        .assert_redirect();

    assert_eq!(reloaded(&first).await?.deleted_at, None);
    assert!(reloaded(&earlier).await?.deleted_at.is_some());
    assert_eq!(audited(&first).await?, ["note.deleted", "note.restored"]);

    Ok(())
}

#[laravel::test]
async fn notes_b12_bulk_archive_and_bulk_tag_change_every_chosen_note_or_none(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = Note::factory().tagged(&["Board"]).create().await?;
    let second = Note::factory().archived().create().await?;
    let full = Note::factory().tagged(&["0", "1", "2", "3", "4"]).create().await?;

    app.post(route!(note_bulk_tags::store)?)
        .acting_as(&user)
        .from(&route!(notes::index)?)
        .json(json!({"ids": [first.id, second.id, full.id], "tag": "q3"}))
        .await
        .assert_invalid(&["tag"]);

    assert_eq!(reloaded(&first).await?.tags.0, ["Board"]);

    app.post(route!(note_bulk_tags::store)?)
        .acting_as(&user)
        .json(json!({"ids": [first.id, second.id], "tag": "board"}))
        .await
        .assert_redirect();

    // The first already has the tag in another case, and is left as it is.
    assert_eq!(reloaded(&first).await?.revision, 1);
    assert_eq!(reloaded(&second).await?.tags.0, ["board"]);

    app.post(route!(note_bulk_archives::store)?)
        .acting_as(&user)
        .json(json!({"ids": [first.id, second.id]}))
        .await
        .assert_redirect();

    assert!(reloaded(&first).await?.archived_at.is_some());
    assert_eq!(audited(&first).await?, ["note.archived"]);
    // Already archived: untouched by the bulk archive.
    assert_eq!(audited(&second).await?, ["note.tags_changed"]);

    Ok(())
}
