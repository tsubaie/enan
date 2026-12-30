use app::http::handlers::{note_people, notes, people, sessions};
use app::models::{Note, Person, PersonKind, User};
use app::support::notes::{MentionTarget, mentioned};
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

async fn participants(note: &Note) -> laravel::Result<Vec<Uuid>> {
    let mut ids: Vec<Uuid> = note.people().get().await?.into_iter().map(|person| person.id).collect();
    ids.sort();

    Ok(ids)
}

async fn write(app: &Application, user: &User, note: &Note, revision: i64, content: &str) {
    app.patch(route!(notes::update, note).unwrap())
        .acting_as(user)
        .json(json!({"revision": revision, "content": content}))
        .await
        .assert_redirect();
}

#[laravel::test]
async fn notes_b08_a_mention_is_a_whole_name_and_the_longest_one_wins(_app: Application) -> laravel::Result<()> {
    let ali = Person::factory().named("Ali").create().await?;
    let ali_hassan = Person::factory().named("Ali Hassan").create().await?;
    let sara = Person::factory().named("سارة العتيبي").create().await?;
    let people = [
        MentionTarget {
            id: ali.id,
            full_name: ali.full_name.clone(),
        },
        MentionTarget {
            id: ali_hassan.id,
            full_name: ali_hassan.full_name.clone(),
        },
        MentionTarget {
            id: sara.id,
            full_name: sara.full_name.clone(),
        },
    ];
    let found = |content: &str| mentioned(content, &people);

    assert_eq!(found("Met @Ali Hassan today."), [ali_hassan.id]);
    assert_eq!(found("Met @Ali, then left."), [ali.id]);
    assert_eq!(found("حضرت @سارة العتيبي، ثم غادرت"), [sara.id]);
    // A longer word is another name, and code is not prose.
    assert!(found("Met @Alison and `@Ali`.\n\n```\n@Ali\n```").is_empty());
    assert!(found("ali@Alibaba.test Ali").is_empty());

    Ok(())
}

#[laravel::test]
async fn notes_b08_saving_the_content_makes_the_mentioned_people_the_participants(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let amal = Person::factory().named("Amal").create().await?;
    let badr = Person::factory().named("Badr").create().await?;
    let note = Note::factory().create().await?;

    write(&app, &user, &note, 1, "With @Amal and @Badr, and @Amal again.").await;

    let mut both = vec![amal.id, badr.id];
    both.sort();
    assert_eq!(participants(&note).await?, both);

    // A save that leaves the content alone leaves the participants alone.
    app.patch(route!(notes::update, &note)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "title": "Board"}))
        .await
        .assert_redirect();
    assert_eq!(participants(&note).await?.len(), 2);

    write(&app, &user, &note, 3, "With @Badr only.").await;
    assert_eq!(participants(&note).await?, [badr.id]);

    app.get(format!("{}?panel={}", route!(notes::index)?, note.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.participants.0.full_name", "Badr")
        .missing("detail.participants.1");

    Ok(())
}

#[laravel::test]
async fn notes_i04_a_participant_in_the_trash_is_hidden_and_kept(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let gone = Person::factory().named("Gone").trashed().create().await?;
    let note = Note::factory().create().await?;

    write(&app, &user, &note, 1, "Thanks to @Gone.").await;

    assert_eq!(participants(&note).await?, [gone.id]);
    app.get(format!("{}?panel={}", route!(notes::index)?, note.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .missing("detail.participants.0");

    Ok(())
}

#[laravel::test]
async fn notes_b03_the_person_facet_keeps_the_notes_they_take_part_in(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let amal = Person::factory().named("Amal").create().await?;
    let with = Note::factory().titled("With Amal").create().await?;
    Note::factory().titled("Without").create().await?;

    write(&app, &user, &with, 1, "Met @Amal.").await;

    app.get(format!("{}?person={}", route!(notes::index)?, amal.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("notes.data.0.title", "With Amal")
        .missing("notes.data.1")
        .equals("counts.all", 1)
        .equals("people.0.full_name", "Amal");

    Ok(())
}

#[laravel::test]
async fn notes_b15_a_person_shows_the_latest_five_notes_that_mention_them_and_their_count(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let amal = Person::factory().named("Amal").create().await?;
    let today = laravel::time::today();

    for day in 0..6 {
        let note = Note::factory().dated(today.saturating_sub(day.days())).create().await?;
        write(&app, &user, &note, 1, "Met @Amal.").await;
    }
    let trashed = Note::factory().trashed().create().await?;
    trashed.people().attach(&amal).await?;
    // The list the count leads to leaves archived notes out, so the count does too.
    let archived = Note::factory().archived().create().await?;
    archived.people().attach(&amal).await?;

    app.get(format!("{}?panel={}", route!(people::index)?, amal.id))
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("people.data.0.note_count", 6)
        .equals("detail.note_count", 6)
        .equals("detail.recent_notes.0.note_date", today.to_string())
        .has("detail.recent_notes.4")
        .missing("detail.recent_notes.5");

    Ok(())
}

#[laravel::test]
async fn notes_b08_a_name_that_is_nobodys_becomes_an_external_person_once(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().create().await?;
    let add = |name: &'static str| {
        app.post(route!(note_people::store, &note).unwrap())
            .form([("full_name", name)])
    };

    add("Noura").await.assert_redirect_to(route!(sessions::create)?);
    add(" ").acting_as(&user).await.assert_invalid(&["full_name"]);
    add(" Noura ")
        .acting_as(&user)
        .from(&route!(notes::index)?)
        .await
        .assert_redirect_to(route!(notes::index)?);
    // A second spelling of a name already there adds nobody, and says so.
    add("noura").acting_as(&user).await.assert_invalid(&["full_name"]);

    let people = Person::query().get().await?;

    assert_eq!(people.len(), 1);
    assert_eq!(people[0].full_name, "Noura");
    assert_eq!(people[0].kind, PersonKind::External);
    assert!(!people[0].is_assignable);

    Ok(())
}

#[laravel::test]
async fn notes_b08_the_action_makes_a_mentioned_name_an_external_person_once(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let person = app::actions::people::mention(&user, "  Huda Omar ")
        .await?
        .expect("nobody has the name");
    assert_eq!(person.full_name, "Huda Omar");
    assert_eq!(person.kind, PersonKind::External);
    assert!(!person.is_assignable);
    assert!(app::actions::people::mention(&user, "huda omar").await?.is_none());

    Ok(())
}

#[laravel::test]
async fn notes_i03_the_action_refuses_a_sixth_tag(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().tagged(&["a", "b", "c", "d", "e"]).create().await?;
    let six = serde_json::from_value(json!({"revision": 1, "tags": ["a", "b", "c", "d", "e", "f"]}))?;

    assert!(app::actions::notes::change(&user, &note, six).await.is_err());
    assert_eq!(Note::find_or_fail(note.id).await?.tags.0.len(), 5);

    let four = serde_json::from_value(json!({"revision": 1, "tags": ["a", "b", "c", "d"]}))?;
    assert_eq!(app::actions::notes::change(&user, &note, four).await?, 2);

    Ok(())
}
