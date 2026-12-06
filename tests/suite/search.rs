use app::actions::search::{Hit, merge_hits};
use app::http::handlers::{search, sessions};
use app::models::{Committee, Kpi, Note, Person, Task, User};
use laravel::model::create;
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_guest_cannot_search(app: Application) -> laravel::Result<()> {
    app.get(format!("{}?q=budget", route!(search::index)?))
        .await
        .assert_redirect_to(route!(sessions::create)?);

    Ok(())
}

#[laravel::test]
async fn search_b01_b07_finds_records_across_modules_with_arabic_normalization_and_literal_wildcards(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let committee = Committee::factory().named("Budget Committee").create().await?;
    let task = create!(Task::factory().titled("Review budget draft") {
        committee_id: committee.id,
    })
    .await?;
    let note = Note::factory().titled("Q4 Budget Notes").create().await?;
    let person = create!(Person::factory().named("Amal Budgeteer") {
        role_title: "Director",
        organization: "Finance",
    })
    .await?;
    let kpi = create!(Kpi::factory().named("Budget variance") {
        category: "Finance",
    })
    .await?;

    // Arabic normalization (diacritics + hamza folding) and literal `%` matching.
    let arabic = Task::factory().titled("إعداد التقرير المالي").create().await?;
    let percent = Task::factory().titled("Save 100% of receipts").create().await?;

    let body = app
        .get(format!("{}?q=budget", route!(search::index)?))
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    let hits = body["hits"].as_array().expect("hits array");

    assert_eq!(body["unavailable"], json!([]));
    assert_eq!(hits.len(), 5);

    let modules: Vec<&str> = hits.iter().filter_map(|h| h["module"].as_str()).collect();
    assert!(modules.contains(&"tasks"));
    assert!(modules.contains(&"notes"));
    assert!(modules.contains(&"people"));
    assert!(modules.contains(&"committees"));
    assert!(modules.contains(&"kpis"));

    // SEARCH-B07: every hit opens the module's list with `?panel={id}`.
    let task_hit = hits.iter().find(|h| h["module"] == "tasks").expect("task hit");
    assert_eq!(task_hit["id"], json!(task.id));
    assert_eq!(task_hit["href"], json!(format!("/tasks?panel={}", task.id)));
    assert_eq!(task_hit["subtitle"], json!("Budget Committee"));

    let note_hit = hits.iter().find(|h| h["module"] == "notes").expect("note hit");
    assert_eq!(note_hit["href"], json!(format!("/notes?panel={}", note.id)));

    let person_hit = hits.iter().find(|h| h["module"] == "people").expect("person hit");
    assert_eq!(person_hit["href"], json!(format!("/people?panel={}", person.id)));
    assert_eq!(person_hit["subtitle"], json!("Director · Finance"));

    let kpi_hit = hits.iter().find(|h| h["module"] == "kpis").expect("kpi hit");
    assert_eq!(kpi_hit["href"], json!(format!("/kpis?panel={}", kpi.id)));
    assert_eq!(kpi_hit["subtitle"], json!("Finance"));

    // SEARCH-B01: Arabic query without hamza/diacritics finds the record written with them.
    let arabic_body = app
        .get(format!("{}?q=اعداد", route!(search::index)?))
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    let arabic_hits = arabic_body["hits"].as_array().expect("arabic hits");
    assert_eq!(arabic_hits.len(), 1);
    assert_eq!(arabic_hits[0]["id"], json!(arabic.id));

    // SEARCH-B01: `%` is escaped and matches literally rather than acting as a wildcard.
    let pct_body = app
        .get(format!("{}?q=100%25", route!(search::index)?))
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    let pct_hits = pct_body["hits"].as_array().expect("percent hits");
    assert_eq!(pct_hits.len(), 1);
    assert_eq!(pct_hits[0]["id"], json!(percent.id));

    Ok(())
}

#[laravel::test]
async fn search_b02_short_query_returns_empty(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Task::factory().titled("Alpha task").create().await?;

    for query in ["", "%20", "a", "%D8%A3"] {
        let body = app
            .get(format!("{}?q={query}", route!(search::index)?))
            .acting_as(&user)
            .await
            .assert_ok()
            .json();

        assert_eq!(body["hits"], json!([]));
        assert_eq!(body["unavailable"], json!([]));
    }

    Ok(())
}

#[laravel::test]
async fn search_b03_prefix_matches_come_first_and_modules_interleave_round_robin(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let substring = Task::factory().titled("Review roadmap").create().await?;
    let prefix = Task::factory().titled("Roadmap for 2027").create().await?;

    let body = app
        .get(format!("{}?q=roadmap", route!(search::index)?))
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    let hits = body["hits"].as_array().expect("hits");

    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0]["id"], json!(prefix.id));
    assert_eq!(hits[0]["rank"], json!(0));
    assert_eq!(hits[1]["id"], json!(substring.id));
    assert_eq!(hits[1]["rank"], json!(1));

    // Direct unit check on `merge_hits`: round-robin interleaving, rank ordering, and total cap.
    let hit = |module: &'static str, title: &str, rank: u8| Hit {
        module,
        id: laravel::str::uuid7(),
        title: title.to_owned(),
        subtitle: None,
        href: format!("/{module}"),
        rank,
    };
    let merged = merge_hits(
        vec![
            vec![hit("tasks", "sub", 1), hit("tasks", "pre", 0), hit("tasks", "t3", 1)],
            vec![hit("notes", "n1", 0), hit("notes", "n2", 1)],
        ],
        4,
    );

    let order: Vec<(&str, &str)> = merged.iter().map(|h| (h.module, h.title.as_str())).collect();
    assert_eq!(
        order,
        vec![("tasks", "pre"), ("notes", "n1"), ("tasks", "sub"), ("notes", "n2")]
    );

    Ok(())
}

#[laravel::test]
async fn search_b05_trashed_records_are_excluded(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    Task::factory().titled("Hidden phoenix task").trashed().create().await?;
    Note::factory().titled("Hidden phoenix note").trashed().create().await?;
    Person::factory()
        .named("Hidden phoenix person")
        .trashed()
        .create()
        .await?;
    Committee::factory()
        .named("Hidden phoenix committee")
        .trashed()
        .create()
        .await?;
    Kpi::factory().named("Hidden phoenix kpi").trashed().create().await?;

    let body = app
        .get(format!("{}?q=phoenix", route!(search::index)?))
        .acting_as(&user)
        .await
        .assert_ok()
        .json();

    assert_eq!(body["hits"], json!([]));

    Ok(())
}

#[laravel::test]
async fn search_b01_b05_finds_notes_by_live_participant_and_ignores_trashed_participants(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let note = Note::factory().titled("Weekly sync").create().await?;
    let live_person = Person::factory().named("Zaid Almansoor").create().await?;
    let trashed_person = Person::factory().named("Tariq Ghostly").trashed().create().await?;

    note.people().attach(live_person.id).await?;
    note.people().attach(trashed_person.id).await?;

    let found = app
        .get(format!("{}?q=almansoor", route!(search::index)?))
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    let note_hits: Vec<&serde_json::Value> = found["hits"]
        .as_array()
        .expect("hits")
        .iter()
        .filter(|h| h["module"] == "notes")
        .collect();
    assert_eq!(note_hits.len(), 1);
    assert_eq!(note_hits[0]["id"], json!(note.id));

    let hidden = app
        .get(format!("{}?q=ghostly", route!(search::index)?))
        .acting_as(&user)
        .await
        .assert_ok()
        .json();
    assert_eq!(hidden["hits"], json!([]));

    Ok(())
}
