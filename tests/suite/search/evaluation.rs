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
        println!(
            "EVAL {}",
            json!({"case":case,"query":query,"target":target,"mode":mode,"api":api,"forbidden":forbidden,"pass":pass,"micros":micros,"calls":calls,"cost_micros":cost})
        );
        samples.push(micros);
    }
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
#[ignore = "synthetic evaluation, run separately with --ignored --nocapture"]
async fn search_b22_evaluation(app: Application) -> laravel::Result<()> {
    app.travel_to(date(2026, 12, 27).at(12, 0, 0, 0).in_tz("UTC")?);
    app.freeze_time();
    let admin = User::factory().admin().create().await?;
    let a = User::factory().scoped().create().await?;
    let b = User::factory().scoped().create().await?;
    let _queue = queue::fake();
    let keys = fixture(&a, &b).await?;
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
