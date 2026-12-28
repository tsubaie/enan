mod evaluation;
mod lexical;

use app::actions::ai_settings::{self, ConnectInput, SemanticSearchAction};
use app::actions::search::{Hit, SearchKind, fuse_module_hits, merge_hits};
use app::actions::settings as settings_actions;
use app::http::handlers::{search, sessions};
use app::models::{
    AccessScope, AiProviderKind, AiRun, AiSlot, Committee, CommitteeDecision, Kpi, Note, Person, Task, User,
};
use app::support::embeddings::embedding_profile;
use laravel::ai;
use laravel::db::{self, Vector, values};
use laravel::http::client;
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::json;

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
async fn search_b03_prefix_matches_come_first_globally(app: Application) -> laravel::Result<()> {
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

    // Direct unit check on `merge_hits`: global rank ordering, and total cap.
    let hit = |module: &'static str, title: &str, rank: u8| Hit {
        kind: if module == "tasks" {
            SearchKind::Tasks
        } else {
            SearchKind::Notes
        },
        revision: 1,
        module,
        id: laravel::str::uuid7(),
        title: title.to_owned(),
        subtitle: None,
        excerpt: None,
        highlights: Vec::new(),
        related: false,
        href: format!("/{module}"),
        rank,
        relevance: 0,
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
        vec![("tasks", "pre"), ("notes", "n1"), ("tasks", "sub"), ("tasks", "t3")]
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

pub(crate) fn basis_vec(axis: usize) -> Vec<f32> {
    let mut v = vec![0.0_f32; 1024];
    v[axis] = 1.0;
    v
}

pub(crate) async fn enable_semantic_search(admin: &User) -> laravel::Result<String> {
    let _http = client::fake().with("api.openai.com/v1/models", json!({ "data": [] }));
    ai_settings::connect(
        admin,
        ConnectInput {
            provider: AiProviderKind::Openai,
            api_key: Some("sk-search-stage4".to_owned()),
            base_url: None,
        },
    )
    .await?
    .expect("openai connected");
    ai_settings::choose_model(
        admin,
        AiSlot::EmbeddingPrimary,
        AiProviderKind::Openai,
        "text-embedding-3-small",
    )
    .await?
    .expect("slot saved");
    settings_actions::update(admin, "ai.enabled", &json!(true))
        .await?
        .expect("ai enabled");
    let queue = queue::fake();
    ai_settings::update_semantic_search(admin, SemanticSearchAction::ApproveAndEnable)
        .await?
        .expect("semantic enabled");
    drop(queue);

    Ok(embedding_profile(AiProviderKind::Openai, "text-embedding-3-small"))
}

#[laravel::test]
async fn search_b15_only_the_strongest_semantic_additions_survive_across_modules(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let profile = enable_semantic_search(&admin).await?;
    let hash = "b".repeat(64);
    let mut tasks = Vec::new();
    for (title, similarity) in [
        ("Budget review", 0.83_f32),
        ("First", 0.82),
        ("Second", 0.81),
        ("Third", 0.80),
        ("Fourth", 0.75),
    ] {
        let task = Task::factory().titled(title).create().await?;
        let mut vector = basis_vec(0);
        vector[0] = similarity;
        vector[1] = (1.0 - similarity * similarity).sqrt();
        db::table("task_embeddings")
            .insert(values! {
                task_id: task.id,
                embedding: Vector::from(vector),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: task.revision,
                embedded_at: laravel::now(),
            })
            .await?;
        tasks.push(task.id);
    }
    let kpi = Kpi::factory().named("Operating margin").create().await?;
    let mut vector = basis_vec(0);
    vector[0] = 0.84;
    vector[1] = (1.0_f32 - 0.84 * 0.84).sqrt();
    db::table("kpi_embeddings")
        .insert(values! {
            kpi_id: kpi.id,
            embedding: Vector::from(vector),
            embedding_profile: profile.as_str(),
            content_hash: hash.as_str(),
            source_revision: kpi.revision,
            embedded_at: laravel::now(),
        })
        .await?;

    let _fake = ai::fake_embeddings().reply([basis_vec(0)]);
    let url = format!("{}?q=budget", route!(search::index)?);
    let body = app.get(url.clone()).acting_as(&admin).await.assert_ok().json();
    let hits = body["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 6);
    assert_eq!(hits[0]["id"], json!(tasks[0]));
    assert!(hits.iter().any(|hit| hit["id"] == json!(kpi.id)));
    assert!(hits.iter().any(|hit| hit["id"] == json!(tasks[4])));
    // Without keyword evidence the same prefix task now consumes a slot.
    let semantic = app
        .get(format!("{url}&mode=semantic"))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    let hits = semantic["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 5);
    assert!(hits.iter().any(|hit| hit["id"] == json!(tasks[3])));
    assert!(!hits.iter().any(|hit| hit["id"] == json!(tasks[4])));

    // OpenAI retrieves both scores above 0.35, but only 0.38 clears the suggestion margin.
    for (similarity, expected_count) in [(0.38_f32, 6), (0.36, 1)] {
        let mut vector = basis_vec(0);
        vector[0] = similarity;
        vector[1] = (1.0 - similarity * similarity).sqrt();
        db::table("task_embeddings")
            .filter(db::col("embedding_profile").eq(profile.as_str()))
            .update(values! { embedding: Vector::from(vector.clone()) })
            .await?;
        db::table("kpi_embeddings")
            .filter(db::col("kpi_id").eq(kpi.id))
            .update(values! { embedding: Vector::from(vector) })
            .await?;
        let body = app.get(url.clone()).acting_as(&admin).await.assert_ok().json();
        assert_eq!(body["hits"].as_array().unwrap().len(), expected_count);
        assert_eq!(body["hits"][0]["id"], json!(tasks[0]));
    }
    Ok(())
}

#[laravel::test]
async fn search_b14_hybrid_semantic_search_finds_meaning_matches_pins_prefix_hits_and_settles_cache_zero(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let profile = enable_semantic_search(&admin).await?;
    let now = laravel::now();
    let hash = "a".repeat(64);

    // Records whose titles do NOT contain the query words "financial planning", except the prefix task.
    let prefix_task = Task::factory().titled("Financial planning kickoff").create().await?;
    let semantic_task = Task::factory().titled("تخصيص ميزانية الربع القادم").create().await?;
    let unrelated_task = Task::factory().titled("Fix office printer jam").create().await?;
    let long_note = Note::factory().titled("Board Offsite Minutes").create().await?;
    let person = Person::factory().named("Salma Al-Qahtani").create().await?;
    let committee = Committee::factory().named("Capital Steering Group").create().await?;
    let decision = create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: "CSG-2026-09",
        title: "Approve treasury reserve policy",
        decision_date: now.in_tz("UTC")?.date(),
        search_text: "csg-2026-09\napprove treasury reserve policy",
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let kpi = Kpi::factory().named("Operating Margin").create().await?;

    // Seed companion embeddings: axis 0 matches our query vector; axis 1 is orthogonal (similarity 0.0).
    let match_vec = Vector::from(basis_vec(0));
    let other_vec = Vector::from(basis_vec(1));

    db::table("task_embeddings")
        .insert([
            values! {
                task_id: semantic_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: semantic_task.revision,
                embedded_at: now.clone(),
            },
            values! {
                task_id: unrelated_task.id,
                embedding: other_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: unrelated_task.revision,
                embedded_at: now.clone(),
            },
        ])
        .await?;

    // Multi-chunk note: chunk 0 is unrelated, chunk 1 (near the end of the note) matches!
    db::table("note_chunks")
        .insert([
            values! {
                id: laravel::str::uuid7(),
                note_id: long_note.id,
                chunk_index: 0_i32,
                char_start: 0_i32,
                char_end: 1000_i32,
                content_hash: hash.as_str(),
                embedding_profile: profile.as_str(),
                embedding: other_vec.clone(),
                embedded_at: now.clone(),
            },
            values! {
                id: laravel::str::uuid7(),
                note_id: long_note.id,
                chunk_index: 1_i32,
                char_start: 900_i32,
                char_end: 2000_i32,
                content_hash: hash.as_str(),
                embedding_profile: profile.as_str(),
                embedding: match_vec.clone(),
                embedded_at: now.clone(),
            },
        ])
        .await?;

    db::table("person_embeddings")
        .insert(values! {
            person_id: person.id,
            embedding: match_vec.clone(),
            embedding_profile: profile.as_str(),
            content_hash: hash.as_str(),
            source_revision: person.revision,
            embedded_at: now.clone(),
        })
        .await?;

    db::table("committee_decision_embeddings")
        .insert(values! {
            committee_decision_id: decision.id,
            embedding: match_vec.clone(),
            embedding_profile: profile.as_str(),
            content_hash: hash.as_str(),
            source_revision: decision.revision,
            embedded_at: now.clone(),
        })
        .await?;

    db::table("kpi_embeddings")
        .insert(values! {
            kpi_id: kpi.id,
            embedding: match_vec.clone(),
            embedding_profile: profile.as_str(),
            content_hash: hash.as_str(),
            source_revision: kpi.revision,
            embedded_at: now.clone(),
        })
        .await?;

    // `mode=keyword` makes zero embedding calls and finds only the lexical prefix hit.
    let fake = ai::fake_embeddings().reply([basis_vec(0)]);
    let kw_body = app
        .get(format!("{}?q=financial+planning&mode=keyword", route!(search::index)?))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    fake.assert_nothing_generated();
    let kw_ids: Vec<&str> = kw_body["hits"]
        .as_array()
        .expect("hits")
        .iter()
        .filter_map(|h| h["id"].as_str())
        .collect();
    assert_eq!(kw_ids, vec![prefix_task.id.to_string()]);

    // Default `mode=hybrid` returns both lexical prefix hit (pinned first within tasks) and all semantic matches,
    // including the note whose 2nd chunk matched, while filtering out the orthogonal negative task.
    let hybrid_body = app
        .get(format!("{}?q=financial+planning", route!(search::index)?))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(hybrid_body["unavailable"], json!([]));
    let hits = hybrid_body["hits"].as_array().expect("hybrid hits");
    let hit_ids: Vec<&str> = hits.iter().filter_map(|h| h["id"].as_str()).collect();

    assert!(hit_ids.contains(&prefix_task.id.to_string().as_str()));
    assert!(hit_ids.contains(&semantic_task.id.to_string().as_str()));
    assert!(hit_ids.contains(&long_note.id.to_string().as_str()));
    assert!(hit_ids.contains(&person.id.to_string().as_str()));
    assert!(hit_ids.contains(&decision.id.to_string().as_str()));
    assert!(hit_ids.contains(&kpi.id.to_string().as_str()));
    assert!(
        !hit_ids.contains(&unrelated_task.id.to_string().as_str()),
        "orthogonal vector must be filtered out by min_similarity threshold"
    );

    // Within tasks, the exact prefix hit (rank 0) stays ahead of the semantic-only hit (rank 1).
    let task_hits: Vec<&serde_json::Value> = hits.iter().filter(|h| h["module"] == "tasks").collect();
    assert_eq!(task_hits[0]["id"], json!(prefix_task.id));
    assert_eq!(task_hits[0]["rank"], json!(0));
    assert_eq!(task_hits[1]["id"], json!(semantic_task.id));
    assert_eq!(task_hits[1]["rank"], json!(1));

    // Second identical search with different capitalization hits the 24-hour embedding cache and settles 0 micros.
    let _cached_body = app
        .get(format!("{}?q=Financial+Planning", route!(search::index)?))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    let runs = AiRun::query()
        .filter(AiRun::capability.eq("embedding_search"))
        .order_by(AiRun::created_at.asc())
        .get()
        .await?;
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].status, AiRun::STATUS_COMPLETED);
    assert_eq!(runs[1].status, AiRun::STATUS_COMPLETED);
    assert_eq!(runs[1].actual_micros, 0);
    assert_eq!(runs[1].input_tokens, 0);

    // `mode=semantic` returns only semantic matches (excluding the unembedded lexical prefix task).
    let semantic_only = app
        .get(format!("{}?q=financial+planning&mode=semantic", route!(search::index)?))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    let sem_ids: Vec<&str> = semantic_only["hits"]
        .as_array()
        .expect("semantic hits")
        .iter()
        .filter_map(|h| h["id"].as_str())
        .collect();
    assert!(!sem_ids.contains(&prefix_task.id.to_string().as_str()));
    assert!(sem_ids.contains(&semantic_task.id.to_string().as_str()));
    assert!(sem_ids.contains(&kpi.id.to_string().as_str()));

    // Relative-distance band & cross-module relevance ordering: a strong KPI match (distance ~0.0)
    // ranks KPIs ahead of weaker tasks and filters out noisy weak hits outside the 0.10 band.
    let mut weak_vec = vec![0.0_f32; 1024];
    weak_vec[0] = 0.89;
    weak_vec[1] = (1.0_f32 - 0.89 * 0.89).sqrt();
    db::table("task_embeddings")
        .filter(db::col("task_id").eq(semantic_task.id))
        .update(values! { embedding: Vector::from(weak_vec) })
        .await?;

    let ranked_body = app
        .get(format!("{}?q=financial+planning&mode=semantic", route!(search::index)?))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    let ranked_ids: Vec<&str> = ranked_body["hits"]
        .as_array()
        .expect("ranked hits")
        .iter()
        .filter_map(|h| h["id"].as_str())
        .collect();
    assert!(
        !ranked_ids.contains(&semantic_task.id.to_string().as_str()),
        "lower-ranked 0.89-similarity task must be dropped when stronger 1.0-similarity matches exist"
    );
    assert!(ranked_ids.contains(&kpi.id.to_string().as_str()));

    // Direct unit check on RRF fusion: prefix hit stays #1, item in both lexical & semantic beats single-list items.
    let mk = |id: laravel::str::Uuid, title: &str, rank: u8| Hit {
        kind: SearchKind::Tasks,
        revision: 1,
        module: "tasks",
        id,
        title: title.to_owned(),
        subtitle: None,
        excerpt: None,
        highlights: Vec::new(),
        related: false,
        href: "/tasks".to_owned(),
        rank,
        relevance: 0,
    };
    let id_prefix = laravel::str::uuid7();
    let id_both = laravel::str::uuid7();
    let id_lex_only = laravel::str::uuid7();
    let id_sem_only = laravel::str::uuid7();
    let fused = fuse_module_hits(
        vec![
            mk(id_prefix, "prefix", 0),
            mk(id_lex_only, "lex", 1),
            mk(id_both, "both", 1),
        ],
        vec![mk(id_sem_only, "sem", 1), mk(id_both, "both", 1)],
        5,
    );
    assert_eq!(fused[0].id, id_prefix);
    assert_eq!(fused[1].id, id_both);

    Ok(())
}

#[laravel::test]
async fn search_b14_semantic_search_enforces_visibility_trash_access_budget_and_graceful_fallback(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let restricted = create!(User::factory() {
        access_scope: AccessScope::Own,
    })
    .await?;
    let profile = enable_semantic_search(&admin).await?;
    let now = laravel::now();
    let hash = "b".repeat(64);
    let match_vec = Vector::from(basis_vec(0));

    // Create records that `restricted` MUST NOT see (admin-owned task/note, trashed task, hidden committee decision).
    let hidden_task = create!(Task::factory().titled("Secret executive bonus") {
        created_by: admin.id,
    })
    .await?;
    let trashed_task = create!(Task::factory().titled("Deleted strategy task").trashed() {
        created_by: restricted.id,
    })
    .await?;
    let hidden_note = create!(Note::factory().titled("Confidential board memo") {
        created_by: admin.id,
    })
    .await?;
    let hidden_committee = Committee::factory().named("Executive Secret Board").create().await?;
    let hidden_decision = create!(CommitteeDecision {
        committee_id: hidden_committee.id,
        reference_code: "ESB-2026-01",
        title: "Confidential severance decision",
        decision_date: now.in_tz("UTC")?.date(),
        search_text: "esb-2026-01\nconfidential severance decision",
        created_by: admin.id,
        updated_by: admin.id,
    })
    .await?;
    let visible_task = create!(Task::factory().titled("Visible keyword fallback task") {
        created_by: restricted.id,
    })
    .await?;

    db::table("task_embeddings")
        .insert([
            values! {
                task_id: hidden_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: hidden_task.revision,
                embedded_at: now.clone(),
            },
            values! {
                task_id: trashed_task.id,
                embedding: match_vec.clone(),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: trashed_task.revision,
                embedded_at: now.clone(),
            },
        ])
        .await?;
    db::table("note_chunks")
        .insert(values! {
            id: laravel::str::uuid7(),
            note_id: hidden_note.id,
            chunk_index: 0_i32,
            char_start: 0_i32,
            char_end: 50_i32,
            content_hash: hash.as_str(),
            embedding_profile: profile.as_str(),
            embedding: match_vec.clone(),
            embedded_at: now.clone(),
        })
        .await?;
    db::table("committee_decision_embeddings")
        .insert(values! {
            committee_decision_id: hidden_decision.id,
            embedding: match_vec.clone(),
            embedding_profile: profile.as_str(),
            content_hash: hash.as_str(),
            source_revision: hidden_decision.revision,
            embedded_at: now.clone(),
        })
        .await?;

    // Restricted viewer sees ZERO hidden/trashed semantic hits (SEARCH-B05).
    let fake = ai::fake_embeddings().reply([basis_vec(0)]);
    let scoped_body = app
        .get(format!("{}?q=compensation+strategy", route!(search::index)?))
        .acting_as(&restricted)
        .await
        .assert_ok()
        .json();
    assert_eq!(scoped_body["hits"], json!([]));
    assert_eq!(scoped_body["unavailable"], json!([]));
    drop(fake);

    // AI-B14: excluding non-admin members stops outbound embedding calls while lexical search keeps working.
    settings_actions::update(&admin, "ai.access", &json!("admins"))
        .await?
        .expect("admins only");
    let fake_blocked = ai::fake_embeddings();
    let lex_body = app
        .get(format!("{}?q=fallback", route!(search::index)?))
        .acting_as(&restricted)
        .await
        .assert_ok()
        .json();
    fake_blocked.assert_nothing_generated();
    assert_eq!(lex_body["hits"][0]["id"], json!(visible_task.id));
    assert_eq!(lex_body["unavailable"], json!([]));
    drop(fake_blocked);

    // AI-B03: local_only blocks external OpenAI query calls and degrades cleanly to lexical search.
    settings_actions::update(&admin, "ai.access", &json!("everyone"))
        .await?
        .expect("everyone");
    settings_actions::update(&admin, "ai.local_only", &json!(true))
        .await?
        .expect("local only");
    let fake_local = ai::fake_embeddings();
    let local_body = app
        .get(format!("{}?q=fallback", route!(search::index)?))
        .acting_as(&restricted)
        .await
        .assert_ok()
        .json();
    fake_local.assert_nothing_generated();
    assert_eq!(local_body["hits"][0]["id"], json!(visible_task.id));
    drop(fake_local);

    // AI-B04: exhausted monthly budget stops outbound query calls and degrades cleanly to lexical search.
    settings_actions::update(&admin, "ai.local_only", &json!(false))
        .await?
        .expect("local off");
    settings_actions::update(&admin, "ai.monthly_budget_micros", &json!(0))
        .await?
        .expect("zero budget");
    let fake_budget = ai::fake_embeddings();
    let budget_body = app
        .get(format!("{}?q=fallback", route!(search::index)?))
        .acting_as(&restricted)
        .await
        .assert_ok()
        .json();
    fake_budget.assert_nothing_generated();
    assert_eq!(budget_body["hits"][0]["id"], json!(visible_task.id));
    drop(fake_budget);

    // Provider network failure degrades silently to lexical search with `unavailable: []`.
    settings_actions::update(&admin, "ai.monthly_budget_micros", &serde_json::Value::Null)
        .await?
        .expect("unlimited");
    let _net_fail = client::fake().with("api.openai.com/v1/embeddings", client::failed_connection());
    let fail_body = app
        .get(format!("{}?q=fallback", route!(search::index)?))
        .acting_as(&restricted)
        .await
        .assert_ok()
        .json();
    assert_eq!(fail_body["hits"][0]["id"], json!(visible_task.id));
    assert_eq!(fail_body["unavailable"], json!([]));

    Ok(())
}

#[laravel::test]
async fn search_b16_global_similarity_and_title_deduplication(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let profile = enable_semantic_search(&admin).await?;
    let hash = "c".repeat(64);
    let embedding = |score: f32| {
        let mut vector = basis_vec(0);
        vector[0] = score;
        vector[1] = (1.0 - score * score).sqrt();
        Vector::from(vector)
    };
    for (title, score) in [
        ("Prepare slides", 0.71),
        ("Prepare slides", 0.71),
        ("تجهيز عرض مؤشرات الأداء الشهرية", 0.70),
        ("Draft agenda", 0.69),
        ("Follow up", 0.68),
        ("Fifth distinct task", 0.67),
    ] {
        let task = Task::factory().titled(title).create().await?;
        db::table("task_embeddings")
            .insert(values! {
                task_id: task.id,
                embedding: embedding(score),
                embedding_profile: profile.as_str(),
                content_hash: hash.as_str(),
                source_revision: task.revision,
                embedded_at: laravel::now(),
            })
            .await?;
    }
    let title = "اجتماع مجلس الإدارة";
    let body = "أداء الأجهزة العامة للربع الثالث";
    let note = create!(Note::factory().titled(title) {
        content: body,
        search_text: app::support::notes::search_text(title, Some(body), &[]),
    })
    .await?;
    db::table("note_chunks")
        .insert(values! {
            id: laravel::str::uuid7(),
            note_id: note.id,
            chunk_index: 0_i32,
            char_start: 0_i32,
            char_end: body.chars().count() as i32,
            content_hash: hash.as_str(),
            embedding_profile: profile.as_str(),
            embedding: embedding(0.66),
            embedded_at: laravel::now(),
        })
        .await?;

    // The same candidate scores must give the same shortlist independent of query language.
    let _fake = ai::fake_embeddings().reply([basis_vec(0)]).reply([basis_vec(0)]);
    for query in ["performance", "نتائج+الربع"] {
        let result = app
            .get(format!("{}?q={query}", route!(search::index)?))
            .acting_as(&admin)
            .await
            .assert_ok()
            .json();
        let hits = result["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 5);
        assert!(!hits.iter().any(|hit| hit["id"] == json!(note.id)));
        assert_eq!(hits.iter().filter(|hit| hit["title"] == "Prepare slides").count(), 1);
        assert!(hits.iter().any(|hit| hit["title"] == "Follow up"));
        assert!(hits.iter().any(|hit| hit["title"] == "Fifth distinct task"));
    }
    Ok(())
}

pub(crate) async fn approve_refinement(admin: &User) -> laravel::Result<String> {
    let _http = client::fake().with("api.openai.com/v1/models", json!({ "data": [] }));
    ai_settings::choose_model(admin, AiSlot::TextPrimary, AiProviderKind::Openai, "gpt-4o-mini")
        .await?
        .expect("text slot");
    let key = ai_settings::overview()
        .await?
        .semantic_search
        .refinement_target
        .unwrap();
    ai_settings::approve_search_text(admin, Some(&key))
        .await?
        .expect("approved text model");
    Ok(key)
}

#[laravel::test]
async fn search_b17_b18_search_b33_translation_finds_a_low_scoring_passage_and_rejects_unrelated_hits(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let profile = enable_semantic_search(&admin).await?;
    approve_refinement(&admin).await?;
    let title = "اجتماع الإدارة";
    let body = "خطط السنة القادمة\n\nناقشنا تجديد العقود قبل نهاية الشهر";
    let note = create!(Note::factory().titled(title) {
        content: body,
        search_text: app::support::notes::search_text(title, Some(body), &[]),
    })
    .await?;
    let unrelated = Task::factory().titled("Prepare slides").create().await?;
    db::table("task_embeddings")
        .insert(values! {
            task_id: unrelated.id, embedding: Vector::from(basis_vec(0)),embedding_profile: profile,
            content_hash:"f".repeat(64),source_revision:unrelated.revision,embedded_at:laravel::now(),
        })
        .await?;
    let _vectors = ai::fake_embeddings().reply([basis_vec(0)]);
    let fake = ai::fake()
        .reply::<ai::AnonymousAgent>(r#"["تجديد العقود"]"#)
        .reply::<ai::AnonymousAgent>("[0]")
        .prevent_stray_prompts();
    let response = app
        .get(format!("{}?q=contract+renewal", route!(search::index)?))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    let hits = response["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 1, "{response}");
    assert_eq!(hits[0]["id"], json!(note.id));
    assert_eq!(hits[0]["related"], true);
    assert!(hits[0]["excerpt"].as_str().unwrap().contains("تجديد العقود"));
    assert_eq!(hits[0]["highlights"], json!(["تجديد", "العقود"]));
    fake.assert_prompted::<ai::AnonymousAgent>(|p| {
        p.text().contains("تجديد العقود") && p.text().contains("Prepare slides")
    });
    for capability in ["search_expand", "search_rerank"] {
        assert_eq!(
            AiRun::query()
                .filter(AiRun::capability.eq(capability) & AiRun::status.eq("completed"))
                .count()
                .await?,
            1
        );
    }
    Ok(())
}

#[laravel::test]
async fn search_b17_empty_ranking_preserves_direct_matches_and_bad_output_falls_back(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_semantic_search(&admin).await?;
    approve_refinement(&admin).await?;
    let direct = Task::factory().titled("مشتريات شهرية").create().await?;
    Task::factory().titled("Procurement").create().await?;
    let _vectors = ai::fake_embeddings().reply([basis_vec(0)]);
    let _fake = ai::fake()
        .reply::<ai::AnonymousAgent>(r#"["procurement"]"#)
        .reply::<ai::AnonymousAgent>("[]")
        .reply::<ai::AnonymousAgent>(r#"["procurement"]"#)
        .reply::<ai::AnonymousAgent>("[999]")
        .prevent_stray_prompts();
    for _ in 0..2 {
        let body = app
            .get(format!("{}?q=مشتريات", route!(search::index)?))
            .acting_as(&admin)
            .await
            .assert_ok()
            .json();
        assert_eq!(body["hits"].as_array().unwrap().len(), 1);
        assert_eq!(body["hits"][0]["id"], json!(direct.id));
    }
    _fake.assert_prompted_times::<ai::AnonymousAgent>(4);
    Ok(())
}

#[laravel::test]
async fn ai_b16_text_search_requires_separate_current_approval(app: Application) -> laravel::Result<()> {
    use app::http::handlers::ai_semantic_search;
    let admin = User::factory().admin().create().await?;
    enable_semantic_search(&admin).await?;
    let key = approve_refinement(&admin).await?;
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({"action":"stop_refining"}))
        .await
        .assert_redirect_to("/");
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({"action":"refine","target":"old"}))
        .await
        .assert_invalid_messages(&[("semantic_search", "destination_changed")]);
    assert!(
        settings_actions::update(&admin, "ai.search_text_approval", &json!(key))
            .await?
            .is_err()
    );
    let _vectors = ai::fake_embeddings().reply([basis_vec(0)]);
    let fake = ai::fake().prevent_stray_prompts();
    app.get(format!("{}?q=planning", route!(search::index)?))
        .acting_as(&admin)
        .await
        .assert_ok();
    fake.assert_nothing_prompted();
    Ok(())
}

#[laravel::test]
async fn search_b17_arabic_expansion_respects_visibility_and_can_return_no_results(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    let profile = enable_semantic_search(&admin).await?;
    approve_refinement(&admin).await?;
    let visible = create!(Note::factory().titled("Staff training schedule") { created_by: member.id }).await?;
    create!(Note::factory().titled("Confidential training material") { created_by: admin.id }).await?;
    let task = create!(Task::factory().titled("Book a room") { created_by: member.id }).await?;
    db::table("task_embeddings")
        .insert(values! {
            task_id: task.id,
            embedding: Vector::from(basis_vec(0)),
            embedding_profile: profile,
            content_hash: "a".repeat(64),
            source_revision: task.revision,
            embedded_at: laravel::now(),
        })
        .await?;
    let _vectors = ai::fake_embeddings().reply([basis_vec(0)]).reply([basis_vec(0)]);
    let fake = ai::fake()
        .reply::<ai::AnonymousAgent>(r#"["training"]"#)
        .reply::<ai::AnonymousAgent>("[0]")
        .reply::<ai::AnonymousAgent>("[]")
        .reply::<ai::AnonymousAgent>("[]")
        .prevent_stray_prompts();
    let response = app
        .get(format!("{}?q=التدريب", route!(search::index)?))
        .acting_as(&member)
        .await
        .assert_ok()
        .json();
    assert_eq!(response["hits"].as_array().unwrap().len(), 1);
    assert_eq!(response["hits"][0]["id"], json!(visible.id));
    fake.assert_prompted::<ai::AnonymousAgent>(|p| {
        p.text().contains("Staff training schedule") && !p.text().contains("Confidential")
    });
    let no_match = app
        .get(format!("{}?q=oceanography", route!(search::index)?))
        .acting_as(&member)
        .await
        .assert_ok()
        .json();
    assert_eq!(no_match["hits"], json!([]));
    fake.assert_prompted_times::<ai::AnonymousAgent>(4);
    Ok(())
}

#[laravel::test]
async fn search_b21_a_weak_cross_language_hit_cannot_displace_stronger_hits(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let profile = enable_semantic_search(&admin).await?;
    for (title, score) in [
        ("خطة سنوية", 0.45_f32),
        ("برامج الموظفين", 0.43),
        ("ورش العمل", 0.42),
        ("الدورات المهنية", 0.41),
        ("التطوير", 0.39),
        ("Staff training", 0.35965),
        ("Other suggestion", 0.358),
    ] {
        let task = Task::factory().titled(title).create().await?;
        let mut vector = basis_vec(0);
        vector[0] = score;
        vector[1] = (1.0 - score * score).sqrt();
        db::table("task_embeddings")
            .insert(values! {
                task_id: task.id,
                embedding: Vector::from(vector),
                embedding_profile: profile.as_str(),
                content_hash: "f".repeat(64),
                source_revision: task.revision,
                embedded_at: laravel::now(),
            })
            .await?;
    }
    let _embedding = ai::fake_embeddings().reply([basis_vec(0)]);
    let text = ai::fake().prevent_stray_prompts();
    let body = app
        .get(format!("{}?q=تدريب", route!(search::index)?))
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    let hits = body["hits"].as_array().unwrap();
    assert_eq!(hits.len(), 5);
    assert_eq!(hits[0]["title"], "خطة سنوية");
    assert!(!hits.iter().any(|hit| hit["title"] == "Staff training"));
    assert!(hits.iter().any(|hit| hit["title"] == "التطوير"));
    assert!(!hits.iter().any(|hit| hit["title"] == "Other suggestion"));
    text.assert_nothing_prompted();
    Ok(())
}

#[laravel::test]
async fn search_b10_recent_rechecks_access_order_and_identity(app: Application) -> laravel::Result<()> {
    use app::http::handlers::recent_searches;
    let member = User::factory().scoped().create().await?;
    let other = User::factory().scoped().create().await?;
    let task = create!(Task::factory().titled("Internal review"){created_by:member.id}).await?;
    let hidden = create!(Task::factory().titled("Private review"){created_by:other.id}).await?;
    let note = create!(Note::factory().titled("Current name"){created_by:member.id,content:"Private passage"}).await?;
    let endpoint = route!(recent_searches::index)?;
    app.get(endpoint.clone())
        .await
        .assert_redirect_to(route!(sessions::create)?);
    let keys = json!([
        {"kind":"notes","id":note.id},{"kind":"tasks","id":hidden.id},
        {"kind":"tasks","id":task.id},{"kind":"tasks","id":task.id},{"kind":"people","id":task.id}
    ]);
    let records = keys
        .to_string()
        .replace('"', "%22")
        .replace('{', "%7B")
        .replace('}', "%7D")
        .replace('[', "%5B")
        .replace(']', "%5D");
    let url = format!("{endpoint}?records={records}");
    let hits = app.get(url.clone()).acting_as(&member).await.assert_ok().json()["hits"].clone();
    assert_eq!(hits.as_array().unwrap().len(), 2);
    assert_eq!(hits[0]["title"], "Current name");
    assert!(hits[0].get("excerpt").is_none());
    assert_eq!(hits[1]["id"], json!(task.id));
    db::table("tasks")
        .filter(Task::id.eq(task.id))
        .update(values! {created_by:other.id})
        .await?;
    db::table("notes")
        .filter(Note::id.eq(note.id))
        .update(values! {deleted_at:laravel::now()})
        .await?;
    assert_eq!(
        app.get(url).acting_as(&member).await.assert_ok().json()["hits"],
        json!([])
    );
    for records in ["invalid", "%5B1,2,3,4,5,6%5D"] {
        assert_eq!(
            app.get(format!("{endpoint}?records={records}"))
                .acting_as(&member)
                .await
                .assert_ok()
                .json()["hits"],
            json!([])
        );
    }
    Ok(())
}

#[laravel::test]
async fn search_b17_revocation_after_reservation_cancels_outbound_passages(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    enable_semantic_search(&admin).await?;
    approve_refinement(&admin).await?;
    let person = create!(Person::factory().named("Search participant"){user_id:member.id,kind:app::models::PersonKind::Internal}).await?;
    Task::factory()
        .titled("Training confidential")
        .owned_by(&person)
        .create()
        .await?;
    let note = create!(Note::factory().titled("Training agenda"){created_by:admin.id}).await?;
    note.people().attach(person.id).await?;
    let _vectors = ai::fake_embeddings().reply([basis_vec(0)]);
    let fake = ai::fake()
        .reply::<ai::AnonymousAgent>(r#"["training"]"#)
        .prevent_stray_prompts();
    // The reservation is the last deterministic database boundary before dispatch...
    db::query!(
        "CREATE OR REPLACE FUNCTION test_search_revoke() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            UPDATE tasks SET owner_id = NULL WHERE title = 'Training confidential';
            DELETE FROM note_person WHERE person_id IN (SELECT id FROM people WHERE user_id = NEW.actor_id);
            RETURN NEW;
        END $$"
    )
    .statement()
    .await?;
    db::query!("CREATE OR REPLACE TRIGGER test_search_revoke AFTER INSERT ON ai_runs FOR EACH ROW WHEN (NEW.capability = 'search_rerank') EXECUTE FUNCTION test_search_revoke()").statement().await?;
    let response = app
        .get(format!("{}?q=التدريب", route!(search::index)?))
        .acting_as(&member)
        .await;
    db::query!("DROP TRIGGER test_search_revoke ON ai_runs")
        .statement()
        .await?;
    db::query!("DROP FUNCTION test_search_revoke()").statement().await?;
    assert_eq!(response.assert_ok().json()["hits"], json!([]));
    fake.assert_prompted_times::<ai::AnonymousAgent>(1);
    assert_eq!(
        AiRun::query()
            .filter(AiRun::capability.eq("search_rerank"))
            .first_or_fail()
            .await?
            .attempts,
        0
    );
    Ok(())
}

#[laravel::test]
async fn search_b17_rechecks_revision_parent_approval_and_account_at_settlement(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    enable_semantic_search(&admin).await?;
    approve_refinement(&admin).await?;
    Task::factory().titled("Training plan").create().await?;
    let committee = Committee::factory().named("Council").create().await?;
    app::actions::committees::create_decision(
        &admin,
        &committee,
        app::actions::committees::NewCommitteeDecision {
            reference_code: Some("WORK-91".into()),
            title: "Delegation".into(),
            rationale: None,
            decision_date: None,
            status: app::models::DecisionStatus::PendingImplementation,
            source_note_id: None,
        },
    )
    .await?
    .unwrap();
    Task::factory().titled("Transport").create().await?;
    let _vectors = ai::fake_embeddings().reply([basis_vec(0)]);
    let fake = ai::fake()
        .reply::<ai::AnonymousAgent>(r#"["training"]"#)
        .reply::<ai::AnonymousAgent>("[0]")
        .reply::<ai::AnonymousAgent>(r#"["delegation"]"#)
        .reply::<ai::AnonymousAgent>("[0]")
        .reply::<ai::AnonymousAgent>(r#"["transport"]"#)
        .reply::<ai::AnonymousAgent>("[0]")
        .prevent_stray_prompts();
    db::query!(
        "CREATE OR REPLACE FUNCTION test_search_settled() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            CASE (SELECT count(*) FROM ai_runs WHERE capability = 'search_rerank')
              WHEN 1 THEN UPDATE tasks SET revision = revision+1, description = 'Changed' WHERE title = 'Training plan';
              WHEN 2 THEN UPDATE committees SET deleted_at = now() WHERE name = 'Council';
              WHEN 3 THEN DELETE FROM settings WHERE key = 'ai.search_text_approval';
              ELSE NULL;
            END CASE;
            RETURN NEW;
        END $$"
    )
    .statement()
    .await?;
    db::query!("CREATE OR REPLACE TRIGGER test_search_settled AFTER UPDATE ON ai_runs FOR EACH ROW WHEN (NEW.capability = 'search_rerank' AND NEW.settled_at IS NOT NULL) EXECUTE FUNCTION test_search_settled()").statement().await?;
    for query in ["التدريب", "التفويض", "النقل"] {
        let body = app
            .get(format!("{}?q={query}", route!(search::index)?))
            .acting_as(&member)
            .await
            .assert_ok()
            .json();
        assert_eq!(body["hits"], json!([]), "{query}");
    }
    fake.assert_prompted_times::<ai::AnonymousAgent>(6);
    db::query!(
        "CREATE OR REPLACE FUNCTION test_search_inactive() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN UPDATE users SET is_active = false WHERE id = NEW.actor_id; RETURN NEW; END $$"
    )
    .statement()
    .await?;
    db::query!("CREATE OR REPLACE TRIGGER test_search_inactive AFTER UPDATE ON ai_runs FOR EACH ROW WHEN (NEW.capability = 'embedding_search' AND NEW.settled_at IS NOT NULL) EXECUTE FUNCTION test_search_inactive()").statement().await?;
    let body = app
        .get(format!("{}?q=transport", route!(search::index)?))
        .acting_as(&member)
        .await
        .assert_ok()
        .json();
    assert_eq!(body["hits"], json!([]));
    Ok(())
}

#[laravel::test]
async fn search_b27_ai_b20_indexed_phrases_are_scoped_fresh_and_skip_both_text_calls(
    app: Application,
) -> laravel::Result<()> {
    use app::http::handlers::ai_semantic_search;
    use app::jobs::{IndexSearchAliases, PlanSearchAliases};
    let admin = User::factory().admin().create().await?;
    let member = User::factory().scoped().create().await?;
    enable_semantic_search(&admin).await?;
    let target = approve_refinement(&admin).await?;
    let visible = create!(Task::factory().titled("صيانة المرافق"){created_by:member.id}).await?;
    let private = create!(Task::factory().titled("صيانة المباني"){created_by:admin.id}).await?;
    let queue = queue::fake();
    assert!(
        settings_actions::update(&admin, "ai.search_alias_approval", &json!(target))
            .await?
            .is_err()
    );
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({"action":"aliases","target":"old"}))
        .await
        .assert_invalid_messages(&[("semantic_search", "destination_changed")]);
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({"action":"aliases","target":target}))
        .await
        .assert_redirect_to("/");
    queue.assert_pushed::<PlanSearchAliases>();
    PlanSearchAliases.handle().await?;
    queue.assert_pushed_where::<IndexSearchAliases>(|job| job.entity_id == visible.id);
    let job = |id| IndexSearchAliases {
        entity_type: "task".into(),
        entity_id: id,
        profile: format!("v1:{target}"),
        continue_batch: false,
    };
    let response = r#"{"ar":["صيانة المرافق"],"en":["Facility maintenance","Building repairs"]}"#;
    let mut fake = ai::fake()
        .reply::<ai::AnonymousAgent>(response)
        .reply::<ai::AnonymousAgent>(response)
        .prevent_stray_prompts();
    job(visible.id).handle().await?;
    job(private.id).handle().await?;
    job(visible.id).handle().await?;
    assert_eq!(ai_settings::overview().await?.semantic_search.aliases_indexed, 2);
    let _vectors = ai::fake_embeddings().reply([basis_vec(0)]);
    for mode in ["keyword", "hybrid"] {
        let result = app
            .get(format!("{}?q=maintenance+facility&mode={mode}", route!(search::index)?))
            .acting_as(&member)
            .await
            .assert_ok()
            .json();
        assert_eq!(result["hits"].as_array().unwrap().len(), 1, "{result}");
        assert_eq!(result["hits"][0]["id"], json!(visible.id));
        assert_eq!(result["hits"][0]["related"], true);
        assert!(!result.to_string().contains("Building repairs"));
    }
    let url = |phrase: &str| format!("/search?q={phrase}&mode=keyword");
    let unrelated = app
        .get(url("facility+repairs"))
        .acting_as(&member)
        .await
        .assert_ok()
        .json();
    assert_eq!(unrelated["hits"], json!([]));
    let id = visible.id;
    db::query!("UPDATE tasks SET revision=revision+1 WHERE id={id}")
        .statement()
        .await?;
    let bumped = app.get(url("facility")).acting_as(&member).await.assert_ok().json();
    assert_eq!(bumped["hits"][0]["id"], json!(id), "{bumped}");
    db::query!("UPDATE tasks SET title='صيانة الحدائق',revision=revision+1 WHERE id={id}")
        .statement()
        .await?;
    let stale = app.get(url("facility")).acting_as(&member).await.assert_ok().json();
    assert_eq!(stale["hits"], json!([]));
    fake = fake.reply::<ai::AnonymousAgent>(r#"{"ar":["صيانة الحدائق"],"en":["Children's facility Q3/Q4 R&D"]}"#);
    job(id).handle().await?;
    let refreshed = app.get(url("facility")).acting_as(&member).await.assert_ok().json();
    assert_eq!(refreshed["hits"][0]["id"], json!(id));
    db::query!("UPDATE tasks SET revision=revision+1 WHERE id={id}")
        .statement()
        .await?;
    assert_eq!(ai_settings::overview().await?.semantic_search.aliases_indexed, 2);
    db::query!("UPDATE tasks SET deleted_at=now() WHERE id={id}")
        .statement()
        .await?;
    let trashed = app.get(url("facility")).acting_as(&member).await.assert_ok().json();
    assert_eq!(trashed["hits"], json!([]));
    ai_settings::approve_aliases(&admin, None).await?.unwrap();
    job(private.id).handle().await?;
    assert_eq!(db::table("search_aliases").count().await?, 0);
    fake.assert_prompted_times::<ai::AnonymousAgent>(3);
    Ok(())
}

#[laravel::test]
async fn search_b27_ai_b20_a_failed_provider_call_uses_no_try(_app: Application) -> laravel::Result<()> {
    use app::jobs::IndexSearchAliases;
    let admin = User::factory().admin().create().await?;
    enable_semantic_search(&admin).await?;
    let target = approve_refinement(&admin).await?;
    let _queue = queue::fake();
    let note = Note::factory().titled("Fleet repairs").create().await?;
    ai_settings::approve_aliases(&admin, Some(&target)).await?.unwrap();
    let _fake = ai::fake().prevent_stray_prompts();
    let job = || IndexSearchAliases {
        entity_type: "note".into(),
        entity_id: note.id,
        profile: format!("v1:{target}"),
        continue_batch: false,
    };
    let runs = || AiRun::query().filter(AiRun::capability.eq("search_alias_index"));
    let failures = || db::table("search_aliases");
    // Asking again at once waits; after ten minutes it asks again, still on the first try.
    for (calls, age) in [(1, "0 minutes"), (1, "15 minutes"), (2, "0 minutes")] {
        job().handle().await?;
        assert_eq!(runs().count().await?, calls);
        assert_eq!(failures().value::<i32>("failures").await?, Some(1));
        db::query!("UPDATE search_aliases SET updated_at=updated_at-{age}::interval")
            .statement()
            .await?;
    }
    assert_eq!(runs().first_or_fail().await?.error_code.as_deref(), Some("network"));
    Ok(())
}

#[laravel::test]
async fn search_b27_ai_b20_resuming_retries_the_records_given_up_on(_app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_semantic_search(&admin).await?;
    let target = approve_refinement(&admin).await?;
    let _queue = queue::fake();
    ai_settings::approve_aliases(&admin, Some(&target)).await?.unwrap();
    let profile = format!("v1:{target}");
    for failures in [3, 1, 0] {
        db::query!(
            "INSERT INTO search_aliases(entity_type,entity_id,source_revision,profile,content_hash,terms,failures,updated_at)
            VALUES ('note',gen_random_uuid(),1,{profile},'hash','',{failures},now())"
        )
        .statement()
        .await?;
    }
    assert_eq!(ai_settings::overview().await?.semantic_search.aliases_failed, 1);
    ai_settings::update_semantic_search(&admin, SemanticSearchAction::Resume)
        .await?
        .unwrap();
    assert_eq!(db::table("search_aliases").count().await?, 2);
    assert_eq!(ai_settings::overview().await?.semantic_search.aliases_failed, 0);
    Ok(())
}

#[laravel::test]
async fn search_b27_ai_b20_indexing_respects_pause_caps_retries_and_live_consent(
    _app: Application,
) -> laravel::Result<()> {
    use app::jobs::IndexSearchAliases;
    let admin = User::factory().admin().create().await?;
    enable_semantic_search(&admin).await?;
    let target = approve_refinement(&admin).await?;
    let _queue = queue::fake();
    let note = Note::factory().titled("Fleet repairs").create().await?;
    let id = note.id;
    let job = || IndexSearchAliases {
        entity_type: "note".into(),
        entity_id: id,
        profile: format!("v1:{target}"),
        continue_batch: false,
    };
    let fake = ai::fake()
        .reply::<ai::AnonymousAgent>("invalid")
        .reply::<ai::AnonymousAgent>(r#"{"ar":["إصلاح المركبات"],"en":["Vehicle maintenance"]}"#)
        .prevent_stray_prompts();
    job().handle().await?;
    ai_settings::approve_aliases(&admin, Some(&target)).await?.unwrap();
    ai_settings::update_semantic_search(&admin, SemanticSearchAction::Pause)
        .await?
        .unwrap();
    job().handle().await?;
    ai_settings::update_semantic_search(&admin, SemanticSearchAction::Resume)
        .await?
        .unwrap();
    settings_actions::update(&admin, "ai.local_only", &json!(true))
        .await?
        .unwrap();
    job().handle().await?;
    settings_actions::update(&admin, "ai.local_only", &json!(false))
        .await?
        .unwrap();
    settings_actions::update(&admin, "ai.semantic_backfill_budget_micros", &json!(0))
        .await?
        .unwrap();
    job().handle().await?;
    assert_eq!(db::table("search_aliases").count().await?, 0);
    settings_actions::update(&admin, "ai.semantic_backfill_budget_micros", &json!(null))
        .await?
        .unwrap();
    job().handle().await?;
    job().handle().await?;
    fake.assert_prompted_times::<ai::AnonymousAgent>(1);
    assert_eq!(ai_settings::overview().await?.semantic_search.aliases_indexed, 0);
    db::query!("UPDATE search_aliases SET updated_at=now()-interval '15 minutes'")
        .statement()
        .await?;
    job().handle().await?;
    fake.assert_prompted_times::<ai::AnonymousAgent>(2);
    assert_eq!(ai_settings::overview().await?.semantic_search.aliases_indexed, 1);
    db::query!("UPDATE notes SET title='Revised',revision=revision+1 WHERE id={id}")
        .statement()
        .await?;
    db::query!(
        "CREATE OR REPLACE FUNCTION revoke_aliases() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN DELETE FROM settings WHERE key='ai.search_alias_approval'; RETURN NEW; END $$"
    )
    .statement()
    .await?;
    db::query!("CREATE TRIGGER revoke_aliases BEFORE INSERT ON ai_runs FOR EACH ROW WHEN (NEW.capability='search_alias_index') EXECUTE FUNCTION revoke_aliases()").statement().await?;
    job().handle().await?;
    fake.assert_prompted_times::<ai::AnonymousAgent>(2);
    assert_eq!(
        AiRun::query()
            .filter(AiRun::capability.eq("search_alias_index") & AiRun::status.eq("cancelled"))
            .count()
            .await?,
        1
    );
    Ok(())
}

#[laravel::test]
async fn search_b27_ai_b20_bilingual_lookup_across_modules_rechecks_parents_and_access(
    app: Application,
) -> laravel::Result<()> {
    use app::actions::committees::{NewCommitteeDecision, create_decision};
    use app::jobs::IndexSearchAliases;
    let admin = User::factory().admin().create().await?;
    let member = User::factory().create().await?;
    enable_semantic_search(&admin).await?;
    let target = approve_refinement(&admin).await?;
    let _queue = queue::fake();
    ai_settings::approve_aliases(&admin, Some(&target)).await?.unwrap();
    let note = Note::factory().titled("Wind power").create().await?;
    let person =
        create!(Person::factory().named("Renewable Analyst"){notes:Some("Never include this".to_owned())}).await?;
    let kpi = Kpi::factory().named("Energy use").create().await?;
    let committee = Committee::factory().named("Power").create().await?;
    let decision = create_decision(
        &admin,
        &committee,
        NewCommitteeDecision {
            reference_code: Some("E-491".into()),
            title: "Energy".into(),
            rationale: None,
            decision_date: None,
            status: app::models::DecisionStatus::PendingImplementation,
            source_note_id: None,
        },
    )
    .await?
    .unwrap();
    let response = r#"{"ar":["الطاقة المتجددة"],"en":["Renewable energy"]}"#;
    let fake = ai::fake()
        .reply::<ai::AnonymousAgent>(response)
        .reply::<ai::AnonymousAgent>(response)
        .reply::<ai::AnonymousAgent>(response)
        .reply::<ai::AnonymousAgent>(response)
        .reply::<ai::AnonymousAgent>(response)
        .prevent_stray_prompts();
    for (kind, id) in [
        ("note", note.id),
        ("person", person.id),
        ("kpi", kpi.id),
        ("committee", committee.id),
        ("committee_decision", decision.id),
    ] {
        IndexSearchAliases {
            entity_type: kind.into(),
            entity_id: id,
            profile: format!("v1:{target}"),
            continue_batch: false,
        }
        .handle()
        .await?;
    }
    fake.assert_prompted::<ai::AnonymousAgent>(|p| {
        p.text().contains("Renewable Analyst") && !p.text().contains("Never include this")
    });
    let url = "/search?q=الطاقة+المتجددة&mode=keyword";
    let results = app.get(url).acting_as(&member).await.assert_ok().json();
    assert_eq!(results["hits"].as_array().unwrap().len(), 5, "{results}");
    let id = committee.id;
    db::query!("UPDATE committees SET deleted_at=now() WHERE id={id}")
        .statement()
        .await?;
    let results = app.get(url).acting_as(&member).await.assert_ok().json();
    assert_eq!(results["hits"].as_array().unwrap().len(), 3, "{results}");
    settings_actions::update(&admin, "ai.access", &json!("admins"))
        .await?
        .unwrap();
    let results = app.get(url).acting_as(&member).await.assert_ok().json();
    assert_eq!(results["hits"], json!([]));
    Ok(())
}

#[laravel::test]
async fn search_b27_vector_fallback_requires_a_clear_winner_without_lexical_evidence(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let profile = enable_semantic_search(&admin).await?;
    let target = approve_refinement(&admin).await?;
    let _queue = queue::fake();
    ai_settings::approve_aliases(&admin, Some(&target)).await?.unwrap();
    for (title, score) in [("Wind energy", 0.78_f32), ("Soil testing", 0.77)] {
        let task = Task::factory().titled(title).create().await?;
        let mut vector = basis_vec(0);
        vector[0] = score;
        vector[1] = (1.0 - score * score).sqrt();
        db::table("task_embeddings")
            .insert(values! {
                task_id:task.id,embedding:Vector::from(vector),embedding_profile:profile.as_str(),
                source_revision:task.revision,content_hash:"e".repeat(64),embedded_at:laravel::now(),
            })
            .await?;
    }
    let _vectors = ai::fake_embeddings()
        .reply([basis_vec(0)])
        .reply([basis_vec(0)])
        .reply([basis_vec(0)]);
    let _fake = ai::fake().prevent_stray_prompts();
    let clustered = app.get("/search?q=traffic").acting_as(&admin).await.assert_ok().json();
    assert_eq!(clustered["hits"], json!([]));
    let task = Task::factory().titled("تحسين الطرق").create().await?;
    db::table("task_embeddings")
        .insert(values! {
            task_id:task.id,embedding:Vector::from(basis_vec(0)),embedding_profile:profile.as_str(),
            source_revision:task.revision,content_hash:"a".repeat(64),embedded_at:laravel::now(),
        })
        .await?;
    let clear = app
        .get("/search?q=road+improvements")
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(clear["hits"].as_array().unwrap().len(), 1);
    assert_eq!(clear["hits"][0]["id"], json!(task.id));
    let exact = app
        .get("/search?q=wind+energy")
        .acting_as(&admin)
        .await
        .assert_ok()
        .json();
    assert_eq!(exact["hits"].as_array().unwrap().len(), 1);
    assert_eq!(exact["hits"][0]["title"], "Wind energy");
    Ok(())
}

#[laravel::test]
async fn ai_b15_cleared_index_waits_until_a_backfill_is_requested(app: Application) -> laravel::Result<()> {
    use app::http::handlers::ai_semantic_search;
    use app::jobs::BackfillEmbeddings;
    let admin = User::factory().admin().create().await?;
    enable_semantic_search(&admin).await?;
    Task::factory().titled("Planning").create().await?;
    let queue = queue::fake();
    ai_settings::clear_semantic_index(&admin).await?;
    let state = ai_settings::overview().await?.semantic_search;
    assert_eq!(state.total_eligible_records, 1);
    assert_eq!(state.indexed_records, 0);
    assert!(!state.indexing_in_progress);
    app.put(route!(ai_semantic_search::update)?)
        .from("/")
        .acting_as(&admin)
        .json(json!({"action":"resume"}))
        .await
        .assert_redirect_to("/");
    queue.assert_pushed::<BackfillEmbeddings>();
    Ok(())
}

#[laravel::test]
async fn search_b05_b10_trashed_parents_hide_subtasks_from_search_and_recents(app: Application) -> laravel::Result<()> {
    use app::http::handlers::recent_searches;
    let user = User::factory().admin().create().await?;
    let parent = Task::factory().titled("Weekly planning").create().await?;
    let child = Task::factory()
        .subtask_of(&parent)
        .titled("Workshop agenda")
        .create()
        .await?;
    let search = format!("{}?q=workshop&mode=keyword", route!(search::index)?);
    let recent = format!(
        "{}?records=%5B%7B%22kind%22:%22tasks%22,%22id%22:%22{}%22%7D%5D",
        route!(recent_searches::index)?,
        child.id
    );
    for url in [&search, &recent] {
        let body = app.get(url.as_str()).acting_as(&user).await.assert_ok().json();
        assert_eq!(body["hits"][0]["id"], json!(child.id));
    }
    db::table("tasks")
        .filter(Task::id.eq(parent.id))
        .update(values! {deleted_at:laravel::now()})
        .await?;
    for url in [search, recent] {
        let body = app.get(url).acting_as(&user).await.assert_ok().json();
        assert_eq!(body["hits"], json!([]));
    }
    Ok(())
}
