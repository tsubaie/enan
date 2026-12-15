use app::http::handlers::{notes, sessions};
use app::models::{Note, NoteType, User};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

fn list(query: &str) -> laravel::Result<String> {
    Ok(format!("{}?{query}", route!(notes::index)?))
}

#[laravel::test]
async fn a_guest_is_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    app.get(route!(notes::index)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(notes::store)?)
        .form([("title", "Board")])
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(Note::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn notes_b01_a_note_is_created_dated_today_and_opened(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post(route!(notes::store)?)
        .acting_as(&user)
        .form([
            ("title", "  Board prep  "),
            ("note_type", "board_meeting"),
            ("content", "## Agenda\n\n- [ ] budget"),
        ])
        .await
        .assert_redirect();

    let note = Note::query().first_or_fail().await?;

    assert_eq!(note.title, "Board prep");
    assert_eq!(note.note_type, Some(NoteType::BoardMeeting));
    assert_eq!(note.note_date, laravel::time::today());
    assert_eq!(note.created_by, Some(user.id));
    assert_eq!(note.search_text, "board prep\nagenda\nbudget\n");

    app.get(list(&format!("panel={}", note.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .component("notes/Index")
        .equals("detail.title", "Board prep")
        .equals("detail.content", "## Agenda\n\n- [ ] budget")
        .equals("detail.band", "today")
        .equals("messages.notes.searchList", "Search notes");

    Ok(())
}

#[laravel::test]
async fn notes_i01_a_note_needs_a_title_and_a_known_type(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let create = |fields: [(&'static str, String); 2]| {
        app.post(route!(notes::store).unwrap())
            .acting_as(&user)
            .from(&route!(notes::index).unwrap())
            .form(fields)
    };

    create([("title", " ".into()), ("note_type", "personal".into())])
        .await
        .assert_invalid(&["title"]);
    create([("title", "a".repeat(501)), ("note_type", "personal".into())])
        .await
        .assert_invalid(&["title"]);
    create([("title", "Fine".into()), ("note_type", "standup".into())])
        .await
        .assert_invalid(&["note_type"]);
    create([("title", "Fine".into()), ("content", "a".repeat(50_001))])
        .await
        .assert_invalid(&["content"]);

    assert_eq!(Note::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn notes_b07_the_record_carries_the_content_as_safe_html(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post(route!(notes::store)?)
        .acting_as(&user)
        .form([
            ("title", "Unsafe"),
            ("content", "<script>alert(1)</script>\n\n**bold**"),
        ])
        .await
        .assert_redirect();

    let note = Note::query().first_or_fail().await?;
    app.get(list(&format!("panel={}", note.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals(
            "detail.content_html",
            "\n<p data-sourcepos=\"3:1-3:8\" dir=\"auto\"><strong data-sourcepos=\"3:1-3:8\">bold</strong></p>\n",
        );

    Ok(())
}

#[laravel::test]
async fn notes_b09_the_record_carries_the_task_wording_its_task_list_uses(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get(list("")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has("messages.tasks");

    Ok(())
}

#[laravel::test]
async fn notes_b06_list_omits_the_note_body_and_excerpt(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Note::factory().written("Review **the budget**").create().await?;

    app.get(list("")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has("notes.data.0.title")
        .missing("notes.data.0.excerpt")
        .missing("notes.data.0.content");

    Ok(())
}

#[laravel::test]
async fn notes_b06_a_note_is_banded_by_how_long_ago_it_was(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let today = laravel::time::today();

    for (title, days) in [("ahead", -1), ("now", 0), ("six", 6), ("thirty", 30), ("old", 31)] {
        Note::factory()
            .titled(title)
            .dated(today.saturating_sub(i64::from(days).days()))
            .create()
            .await?;
    }

    // NOTES-B05: newest date first.
    app.get(route!(notes::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("notes.data", 5)
        .equals("notes.data.0.band", "upcoming")
        .equals("notes.data.1.band", "today")
        .equals("notes.data.2.band", "week")
        .equals("notes.data.3.band", "month")
        .equals("notes.data.4.band", "earlier")
        .equals("notes.data.4.title", "old");

    Ok(())
}
