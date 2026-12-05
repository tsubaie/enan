use app::http::handlers::notes;
use app::models::{Note, NoteType, User};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

fn list(query: &str) -> laravel::Result<String> {
    Ok(format!("{}?{query}", route!(notes::index)?))
}

#[laravel::test]
async fn notes_b02_each_view_lists_what_its_count_says(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let today = laravel::time::today();

    Note::factory().titled("plain").create().await?;
    Note::factory()
        .titled("board")
        .typed(NoteType::BoardMeeting)
        .create()
        .await?;
    Note::factory()
        .titled("old personal")
        .typed(NoteType::Personal)
        .dated(today.saturating_sub(7.days()))
        .create()
        .await?;
    Note::factory()
        .titled("shelved")
        .typed(NoteType::BoardMeeting)
        .archived()
        .create()
        .await?;
    Note::factory().titled("binned").archived().trashed().create().await?;

    for (view, shown) in [
        ("all", 3),
        ("this_week", 2),
        ("board_meeting", 1),
        ("personal", 1),
        ("other", 0),
        ("archived", 1),
        ("trash", 1),
    ] {
        app.get(list(&format!("view={view}"))?)
            .acting_as(&user)
            .await
            .assert_inertia()
            .has_count("notes.data", shown)
            .equals(&format!("counts.{view}"), shown)
            .equals("filters.view", view);
    }

    Ok(())
}

#[laravel::test]
async fn notes_b02_an_archived_note_is_found_by_a_search_and_flagged(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    Note::factory().titled("Budget shelved").archived().create().await?;
    Note::factory().titled("Budget binned").trashed().create().await?;

    app.get(list("q=budget")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("notes.data", 1)
        .equals("notes.data.0.title", "Budget shelved")
        .equals("counts.all", 1)
        .equals("counts.trash", 1);
    // Without a search it stays out of the list.
    app.get(route!(notes::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("notes.data", 0);

    Ok(())
}

#[laravel::test]
async fn notes_b03_b04_facets_and_search_narrow_together(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    Note::factory()
        .titled("أهداف الإدارة")
        .typed(NoteType::Personal)
        .tagged(&["Board", "q3"])
        .create()
        .await?;
    Note::factory()
        .titled("Board goals")
        .tagged(&["Board"])
        .create()
        .await?;
    Note::factory()
        .titled("Other")
        .typed(NoteType::Personal)
        .create()
        .await?;

    app.get(list("tag=Board")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("notes.data", 2)
        .equals("counts.personal", 1);
    app.get(list("tag=Board&note_type=personal")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("notes.data", 1);
    // Arabic is folded: a hamza or a diacritic typed differently still finds the note.
    app.get(list("q=اهدافنا")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("notes.data", 0);
    app.get(list("q=اهداف%20الادارة")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("notes.data", 1)
        .has_count("tags", 2)
        .equals("tags.0.tag", "Board")
        .equals("tags.0.count", 2);

    Ok(())
}

#[laravel::test]
async fn notes_b05_notes_sort_by_title_or_by_when_they_were_made(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    Note::factory().titled("beta").create().await?;
    Note::factory().titled("Alpha").create().await?;

    app.get(list("sort=title")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("notes.data.0.title", "Alpha")
        .equals("filters.sort", "title");
    app.get(list("sort=created_at")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("notes.data.0.title", "Alpha");

    Ok(())
}
