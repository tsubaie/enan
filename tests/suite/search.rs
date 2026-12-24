use app::actions::ai_settings::{self, ConnectInput, SemanticSearchAction};
use app::actions::search::{Hit, fuse_module_hits, merge_hits};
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

fn basis_vec(axis: usize) -> Vec<f32> {
    let mut v = vec![0.0_f32; 1024];
    v[axis] = 1.0;
    v
}

async fn enable_semantic_search(admin: &User) -> laravel::Result<String> {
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
    // ranks KPIs ahead of weaker tasks and filters out noisy weak hits outside the 0.12 band.
    let mut weak_vec = vec![0.0_f32; 1024];
    weak_vec[0] = 0.45;
    weak_vec[1] = (1.0_f32 - 0.45 * 0.45).sqrt();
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
        "weak 0.45-similarity task must be dropped when stronger 1.0-similarity matches exist"
    );
    assert!(ranked_ids.contains(&kpi.id.to_string().as_str()));

    // Direct unit check on RRF fusion: prefix hit stays #1, item in both lexical & semantic beats single-list items.
    let mk = |id: laravel::str::Uuid, title: &str, rank: u8| Hit {
        module: "tasks",
        id,
        title: title.to_owned(),
        subtitle: None,
        href: "/tasks".to_owned(),
        rank,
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
