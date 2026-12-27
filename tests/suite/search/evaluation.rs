use super::*;
use app::actions::{committees, embeddings, kpis, notes, people, tasks};
use laravel::str::Uuid;
use laravel::time::civil::date;
use laravel::validation::Sometimes::{Missing, Present};
use std::collections::HashMap;
use std::time::Instant;

type Keys = HashMap<Uuid, &'static str>;

async fn fixture(a: &User, b: &User) -> laravel::Result<Keys> {
    let mut keys = Keys::new();
    for (key, title, body, due) in [
        (
            "T1",
            "Review allocations",
            Some("Confirm the annual budget with Finance"),
            None,
        ),
        ("T2", "Q3 2026 Budget Allocation", None, None),
        ("T3", "Staff training schedule", None, None),
        ("T4", "prepare for BoD", None, Some(date(2027, 1, 1))),
        ("T5", "prepare for BoD", None, Some(date(2027, 1, 2))),
        ("T6", "مهمة لريم الجربي", None, None),
        ("T7", "إعداد عرض لي", None, None),
        ("T8", "Book a room", None, None),
        ("T9", "Prepare quarterly slides", Some("Board meeting logistics"), None),
        (
            "T10",
            "Review vendor renewal terms",
            Some("Extend the supplier contract"),
            None,
        ),
        ("X2", "Training vault", Some("privateX2"), None),
    ] {
        let owner = if key.starts_with('X') { b } else { a };
        let task = tasks::add(
            owner,
            tasks::NewTask {
                title: title.into(),
                description: body.map(Into::into),
                status: app::models::TaskStatus::NextAction,
                priority: None,
                due_date: due,
                owner_id: None,
                parent_id: None,
                committee_id: None,
                source_note_id: None,
            },
        )
        .await?;
        assert!(tasks::open_record(owner, Some(task.id)).await?.is_some());
        keys.insert(task.id, key);
    }
    let mut participant = None;
    for (key, name, org, role, email) in [
        (
            "P1",
            "ريم الجربي",
            "شركة المدار",
            "مديرة المشتريات",
            "reem@example.test",
        ),
        ("P2", "Lina Haddad", "Atlas Advisory", "Treasurer", "lina@example.test"),
    ] {
        let person = people::create(
            a,
            people::NewPerson {
                full_name: name.into(),
                kind: app::models::PersonKind::Internal,
                notes: None,
                is_assignable: true,
                confirm_duplicate: false,
            },
        )
        .await?
        .unwrap();
        people::update(
            a,
            &person,
            people::EditPerson {
                revision: person.revision,
                full_name: Missing,
                display_name: Missing,
                honorific: Missing,
                organization: Present(Some(org.into())),
                role_title: Present(Some(role.into())),
                email: Present(Some(email.into())),
                kind: Missing,
                phone: Missing,
                notes: Missing,
                tags: Missing,
                is_assignable: Missing,
                color_hue: Missing,
                initials: Missing,
            },
        )
        .await?;
        keys.insert(person.id, key);
        if key == "P1" {
            participant = Some(person.id);
        }
    }
    let filler = (1..=40)
        .map(|i| format!("Paragraph {i}"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let long = format!("{filler}\n\nThe cobalt lighthouse requires inspection in September\n\n{filler}");
    for (key, title, body) in [
        (
            "N1",
            "اجتماع مجلس الإدارة — 22 ديسمبر 2026",
            "أداء الأجهزة العامة للربع الثالث من 2026\n\nأداء استراتيجية المركز ومراجعتها",
        ),
        ("N2", "محضر المشتريات", "ناقشنا تجديد العقود قبل نهاية الشهر"),
        ("N3", "محضر المالية", "اعتماد ميزانية التشغيل للسنة القادمة"),
        ("N4", "مراجعة التقارير", "تقرير المتابعة السنوي"),
        ("N5", "Archive minutes", &long),
        ("X1", "Confidential training material", "privateX1"),
    ] {
        let owner = if key.starts_with('X') { b } else { a };
        let note = notes::add(
            owner,
            notes::NewNote {
                title: title.into(),
                content: Some(body.into()),
                note_type: None,
                note_date: None,
                committee_id: None,
            },
        )
        .await?;
        if key == "N4" {
            notes::tag_many(a, &[note.id], "executive").await?;
            note.people().attach(participant.unwrap()).await?;
        }
        assert!(notes::open_record(owner, Some(note.id)).await?.is_some());
        keys.insert(note.id, key);
    }
    for (key, name, body) in [
        ("C1", "اللجنة المالية", "دراسة المصروفات"),
        ("X3", "Training council", "privateX3"),
    ] {
        let owner = if key == "C1" { a } else { b };
        let committee = committees::create(
            owner,
            committees::NewCommittee {
                name: name.into(),
                description: Some(body.into()),
                ownership: None,
                scope: Default::default(),
                status: Default::default(),
            },
        )
        .await?
        .unwrap();
        keys.insert(committee.id, key);
        for (decision, code, title, rationale) in [
            ("D1", "RES-2026-04", "Procurement approval", Some("Supplier exception")),
            ("D2", "RES-2026-040", "Office relocation", None),
            ("X4", "SEC-2026-01", "Training approval", Some("privateX4")),
        ] {
            if decision.starts_with('X') != key.starts_with('X') {
                continue;
            }
            let record = committees::create_decision(
                owner,
                &committee,
                committees::NewCommitteeDecision {
                    reference_code: Some(code.into()),
                    title: title.into(),
                    rationale: rationale.map(Into::into),
                    decision_date: None,
                    status: app::models::DecisionStatus::PendingImplementation,
                    source_note_id: None,
                },
            )
            .await?
            .unwrap();
            keys.insert(record.id, decision);
        }
        assert!(committees::open_record(owner, Some(committee.id)).await?.is_some());
    }
    for (key, name, category) in [
        ("K1", "Budget allocation", "Finance"),
        ("K2", "معدل الإنجاز", "تشغيل"),
        ("X5", "Training compliance", "privateX5"),
    ] {
        let owner = if key == "X5" { b } else { a };
        let kpi = kpis::create(
            owner,
            kpis::NewKpi {
                name: name.into(),
                category: Some(category.into()),
                unit: Default::default(),
                direction: Default::default(),
                frequency: Default::default(),
                objective_id: None,
                owner_id: None,
                notes: None,
                reminders_enabled: false,
            },
        )
        .await?;
        assert!(kpis::open_record(owner, Some(kpi.id)).await?.is_some());
        keys.insert(kpi.id, key);
    }
    Ok(keys)
}

async fn replay(app: &Application, user: &User, keys: &Keys, mode: &str) -> laravel::Result<()> {
    let queries: Vec<(String, String, String)> = serde_json::from_str(include_str!("queries.json")).unwrap();
    let mut samples = Vec::new();
    let mut passed = 0;
    for (case, query, target) in queries {
        let url = format!(
            "{}?q={}&mode={}",
            route!(search::index)?,
            query.replace(' ', "+"),
            if mode == "keyword" { "keyword" } else { "hybrid" }
        );
        let before = AiRun::query().count().await?;
        let start = Instant::now();
        let response = app.get(url).acting_as(user).await;
        let micros = start.elapsed().as_micros();
        let body = response.assert_ok().json();
        assert_eq!(body["unavailable"], json!([]));
        let hits = body["hits"].as_array().unwrap();
        let api: Vec<_> = hits
            .iter()
            .map(|hit| keys[&serde_json::from_value::<Uuid>(hit["id"].clone()).unwrap()])
            .collect();
        assert!(api.iter().all(|key| !key.starts_with('X')));
        let runs = AiRun::query().order_by(AiRun::id.desc()).limit(4).get().await?;
        let calls = AiRun::query().count().await? - before;
        let cost: i64 = runs.iter().take(calls as usize).map(|run| run.actual_micros).sum();
        let pass = if target == "-" {
            api.is_empty()
        } else {
            api.iter().take(3).any(|key| *key == target)
        };
        let forbidden: Vec<_> = api
            .iter()
            .filter(|key| case.starts_with('B') && matches!(**key, "T4" | "T5" | "T6" | "T7" | "T8" | "T9"))
            .collect();
        if case.starts_with('L') || target == "-" {
            assert!(pass, "{mode} {case} {query:?} expected {target} in {api:?}");
        }
        if matches!(case.as_str(), "L01" | "L02") && target != "-" {
            assert_eq!(api.first(), Some(&target.as_str()));
            assert_eq!(calls, 0);
        }
        assert!(forbidden.is_empty(), "{mode} {case} {query:?} returned {forbidden:?}");
        if mode == "keyword" {
            assert_eq!(calls, 0);
        }
        passed += usize::from(pass);
        println!(
            "EVAL {}",
            json!({"case":case,"query":query,"target":target,"mode":mode,"api":api,"forbidden":forbidden,"pass":pass,"micros":micros,"calls":calls,"cost_micros":cost})
        );
        samples.push(micros);
    }
    assert!(passed >= 58, "{mode} regressed to {passed} successes");
    samples.sort_unstable();
    println!(
        "SUMMARY {mode} n={} p50={} p95={}",
        samples.len(),
        samples[samples.len() / 2],
        samples[(samples.len() * 95).div_ceil(100) - 1]
    );
    Ok(())
}

#[laravel::test]
async fn search_b22_evaluation(app: Application) -> laravel::Result<()> {
    app.travel_to(date(2026, 12, 27).at(12, 0, 0, 0).in_tz("UTC")?);
    app.freeze_time();
    let admin = User::factory().admin().create().await?;
    let a = User::factory().scoped().create().await?;
    let b = User::factory().scoped().create().await?;
    let _queue = queue::fake();
    let keys = fixture(&a, &b).await?;
    let denied = User::factory().scoped().create().await?;
    for (id, key) in &keys {
        if !key.starts_with('X') {
            continue;
        }
        let q = format!("private{key}");
        for (viewer, visible) in [(&b, true), (&a, false), (&denied, false)] {
            let url = format!("{}?q={q}&mode=keyword", route!(search::index)?);
            let result = app.get(url).acting_as(viewer).await.assert_ok().json();
            assert_eq!(
                result["hits"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|hit| hit["id"] == json!(id)),
                visible
            );
        }
    }
    for (id, key) in &keys {
        if key.starts_with('X') {
            continue;
        }
        let text = match key.as_bytes()[0] {
            b'T' => Task::find_or_fail(*id).await?.search_text,
            b'N' => Note::find_or_fail(*id).await?.search_text,
            b'P' => {
                let person = Person::find_or_fail(*id).await?;
                app::support::embeddings::render_person(
                    &person.full_name,
                    person.display_name.as_deref(),
                    person.role_title.as_deref(),
                    person.organization.as_deref(),
                )
            }
            b'C' => Committee::find_or_fail(*id).await?.search_text,
            b'D' => CommitteeDecision::find_or_fail(*id).await?.search_text,
            b'K' => Kpi::find_or_fail(*id).await?.search_text,
            _ => unreachable!(),
        };
        println!("FIXTURE {}", json!([key, text]));
    }
    replay(&app, &a, &keys, "keyword").await?;
    let profile = enable_semantic_search(&admin).await?;
    let _embedding = ai::fake_embeddings();
    let report = embeddings::backfill_all_sync().await?;
    assert_eq!(report.stopped_reason, None);
    assert_eq!(embeddings::count_indexed_records(&profile).await?, keys.len() as u64);
    replay(&app, &a, &keys, "hybrid-fake").await?;
    approve_refinement(&admin).await?;
    let _chat = ai::fake().reply::<ai::AnonymousAgent>("[]");
    replay(&app, &a, &keys, "chat-fake").await?;
    Ok(())
}

#[laravel::test]
#[ignore = "synthetic PostgreSQL query plans and latency samples"]
async fn search_b25_load(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let scoped = User::factory().scoped().create().await?;
    let mut previous = 0;
    for size in [1000_i32, 10000, 100000] {
        let owner = scoped.id;
        let other = user.id;
        let start = Instant::now();
        db::query!("INSERT INTO tasks(id, title, search_text, created_by, created_at, updated_at)
            SELECT gen_random_uuid(), title, title || chr(10), CASE WHEN n % 100 = 0 THEN {owner} ELSE {other} END, now(), now()
            FROM (SELECT n, CASE WHEN n % 500 = 0 THEN 'annual budget review'
                WHEN n % 7 = 0 THEN 'training schedule' ELSE 'project ' || n END AS title
                FROM generate_series({previous}::int+1, {size}::int) AS n) AS records")
            .statement().await?;
        previous = size;
        println!("INSERT {size} {}", start.elapsed().as_millis());
        db::query!("ANALYZE tasks").statement().await?;
        for search in ["annual review", "schedule", "Q3", "budegt"] {
            let rows = if search == "budegt" {
                db::query!("EXPLAIN (ANALYZE, BUFFERS) SELECT id FROM tasks WHERE deleted_at IS NULL AND
                    (search_text LIKE '%bud%' OR search_text LIKE '%ude%' OR search_text LIKE '%deg%' OR search_text LIKE '%egt%')
                    ORDER BY word_similarity({search}, search_text) DESC LIMIT 15").select().await?
            } else if search == "schedule" {
                let pattern = format!("%{search}%");
                db::query!("EXPLAIN (ANALYZE, BUFFERS) SELECT id FROM tasks WHERE deleted_at IS NULL
                    AND search_text LIKE {pattern} ORDER BY CASE WHEN split_part(search_text, chr(10), 1) = {search} THEN 3
                    WHEN starts_with(search_text, {search}) THEN 2
                    WHEN strpos(split_part(search_text, chr(10), 1), {search}) > 0 THEN 1 ELSE 0 END DESC LIMIT 15").select().await?
            } else if search == "Q3" {
                db::query!(
                    "EXPLAIN (ANALYZE, BUFFERS) SELECT id FROM tasks WHERE deleted_at IS NULL AND
                    enan_document_v1(search_text) @@ plainto_tsquery('simple',enan_terms_v1({search})) LIMIT 15"
                )
                .select()
                .await?
            } else {
                let pattern = format!("%{search}%");
                db::query!("EXPLAIN (ANALYZE, BUFFERS) SELECT id FROM tasks WHERE deleted_at IS NULL AND
                    (search_text LIKE {pattern} OR enan_document_v1(search_text) @@ plainto_tsquery('simple',enan_terms_v1({search})))
                    ORDER BY CASE WHEN starts_with(search_text, {search}) THEN 2
                    WHEN strpos(split_part(search_text, chr(10), 1), {search}) > 0 THEN 1
                    WHEN strpos(search_text, {search}) > 0 THEN 0
                    ELSE ts_rank(enan_document_v1(search_text),plainto_tsquery('simple',enan_terms_v1({search}))) END DESC LIMIT 15").select().await?
            };
            for row in rows {
                let line: String = row.try_get("QUERY PLAN")?;
                println!("PLAN {size} {search} {line}");
            }
        }
        for viewer in [&user, &scoped] {
            if size == 100000 {
                for concurrency in [10, 25] {
                    let mut times = laravel::task::map(0..100, concurrency, async |i| {
                        let q = ["annual+review", "schedule", "Q3", "budegt", "project+404"][i % 5];
                        let url = format!("{}?q={q}&mode=keyword", route!(search::index)?);
                        let start = Instant::now();
                        let response = app.get(url).acting_as(viewer).await.assert_ok().json();
                        assert_eq!(response["unavailable"], json!([]));
                        Ok::<_, laravel::Error>(start.elapsed().as_micros())
                    })
                    .await?;
                    times.sort_unstable();
                    println!(
                        "CONCURRENT {concurrency} all={} p50={} p95={} p99={}",
                        viewer.sees_all(),
                        times[49],
                        times[94],
                        times[98]
                    );
                }
            }
            for _ in 0..3 {
                let mut durations = Vec::new();
                let mut query_times = [0_u128; 5];
                for i in 0..100 {
                    let query = ["annual+review", "schedule", "Q3", "budegt", "project+404"][i % 5];
                    let url = format!("{}?q={query}&mode=keyword", route!(search::index)?);
                    let start = Instant::now();
                    app.get(url).acting_as(viewer).await.assert_ok();
                    durations.push(start.elapsed().as_micros());
                    query_times[i % 5] += durations[i];
                }
                println!(
                    "MEANS {size} all={} {:?}",
                    viewer.sees_all(),
                    query_times.map(|sum| sum / 20)
                );
                durations.sort_unstable();
                println!(
                    "LOAD {size} all={} p50={} p95={} p99={}",
                    viewer.sees_all(),
                    durations[49],
                    durations[94],
                    durations[98]
                );
            }
        }
    }
    Ok(())
}
