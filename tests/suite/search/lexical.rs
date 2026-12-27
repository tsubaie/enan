use super::*;
use laravel::time::civil::date;

async fn keyword(app: &Application, user: &User, q: &str) -> laravel::Result<Vec<serde_json::Value>> {
    let url = format!("{}?mode=keyword&q={}", route!(search::index)?, q.replace(' ', "+"));
    Ok(app.get(url).acting_as(user).await.assert_ok().json()["hits"]
        .as_array()
        .unwrap()
        .clone())
}

#[laravel::test]
async fn search_b22_ar01_to_ar14_bidirectional(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let cases: &[(&str, &str, &[&str])] = &[
        ("AR01", "اللجنة المالية", &["المالية", "الماليه", "مالية", "ماليه"]),
        ("AR02", "اللجنة المالية", &["مالي", "المالي"]),
        ("AR03", "اللجنة المالية", &["الماليّة", "اَلْمَالِيَّة", "المــالية"]),
        (
            "AR04",
            "اللجنة المالية",
            &["والمالية", "بالمالية", "للمالية", "وبالمالية", "وللماليه"],
        ),
        (
            "AR05",
            "اللجنة المالية",
            &["اللجنه الماليه", "لجنة ماليه", "الماليه لجنه", "لجنه ماليه"],
        ),
        ("AR06", "تقرير", &["التقرير", "تقارير", "التقارير", "والتقارير"]),
        ("AR07", "قرار", &["القرار", "قرارات", "القرارات", "بالقرارات"]),
        (
            "AR08",
            "استراتيجية",
            &["الاستراتيجية", "إستراتيجية", "استراتيجي", "استراتيجيات", "الاستراتيجيات"],
        ),
        ("AR09", "أداء", &["اداء", "الأداء", "الاداء", "والأداء"]),
        ("AR10", "موظف", &["الموظف", "موظفين", "الموظفون", "موظفة", "الموظفات"]),
        ("AR11", "اجتماع", &["الاجتماع", "اجتماعات", "الاجتماعات", "للاجتماعات"]),
        ("AR12", "إدارة", &["ادارة", "الإدارة", "الإدارات", "إداري"]),
        (
            "AR13",
            "ميزانية",
            &["الميزانية", "ميزانيه", "ميزانيات", "الميزانيات", "وبالميزانيه"],
        ),
        ("AR14", "مشروع", &["المشروع", "مشاريع", "المشاريع", "المشروعات"]),
    ];
    for (case, title, queries) in cases {
        for query in *queries {
            let reverse = if case.starts_with("AR0") && *case < "AR05" {
                "المالية"
            } else {
                title
            };
            for (source, phrase) in [(title, query), (query, &reverse)] {
                let viewer = User::factory().scoped().create().await?;
                let note = notes_for(&viewer, source).await?;
                let hits = keyword(&app, &viewer, phrase).await?;
                assert_eq!(hits.len(), 1, "{case} {source} ← {phrase}");
                assert_eq!(hits[0]["id"], json!(note.id));
                assert_eq!(hits[0]["title"], json!(source));
            }
        }
    }
    assert!(keyword(&app, &user, "ََّ").await?.is_empty());
    Ok(())
}

async fn notes_for(user: &User, title: &str) -> laravel::Result<Note> {
    app::actions::notes::add(
        user,
        app::actions::notes::NewNote {
            title: title.into(),
            content: None,
            note_type: None,
            note_date: None,
            committee_id: None,
        },
    )
    .await
}

#[laravel::test]
async fn search_b22_ar15_ar16_ar19_exact_and_negative(app: Application) -> laravel::Result<()> {
    let user = User::factory().scoped().create().await?;
    let titles = ["مالي", "مالية", "ماليه", "المالية", "الماليه", "اللجنة المالية"];
    for title in titles {
        notes_for(&user, title).await?;
    }
    for title in titles {
        let hits = keyword(&app, &user, title).await?;
        assert_eq!(hits[0]["title"], title);
    }
    for q in ["مالك", "مالح", "ماليزيا", "الشؤون المالية"] {
        assert!(keyword(&app, &user, q).await?.is_empty(), "{q}");
    }
    let other = User::factory().scoped().create().await?;
    for title in ["مالك", "مالح", "ماليزيا"] {
        notes_for(&other, title).await?;
    }
    for q in ["مالية", "الماليه"] {
        assert!(keyword(&app, &other, q).await?.is_empty());
    }
    Ok(())
}

#[laravel::test]
async fn search_b23_l03_l04_l17_l20_l21_global_order(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().named("Budget allocation").create().await?;
    let task = Task::factory().titled("Q3 2026 Budget Allocation").create().await?;
    for q in ["Budget allocation", "BUDGET ALLOCATION"] {
        let hits = keyword(&app, &user, q).await?;
        assert_eq!(hits[0]["id"], json!(kpi.id));
        assert_eq!(hits[1]["id"], json!(task.id));
    }
    for q in ["budget Q3", "Q3 budget", "2026   allocation Q3"] {
        let hits = keyword(&app, &user, q).await?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["id"], json!(task.id));
    }
    for q in ["budegt", "allocaton"] {
        assert!(!keyword(&app, &user, q).await?.is_empty());
    }
    for title in [
        "Orchid charter A",
        "Orchid charter B",
        "Orchid charter C",
        "Board calendar",
        "Board calendar update",
    ] {
        notes_for(&user, title).await?;
    }
    let description = "Board calendar and orchid charter";
    create!(Task::factory().titled("Review") {description:description,search_text:app::support::tasks::search_text("Review",Some(description))}).await?;
    let hits = keyword(&app, &user, "orchid charter").await?;
    assert!(hits.iter().take(3).all(|hit| hit["module"] == "notes"));
    let hits = keyword(&app, &user, "Board calendar").await?;
    assert_eq!(hits[0]["title"], "Board calendar");
    assert_eq!(hits[1]["title"], "Board calendar update");
    assert_eq!(hits[2]["module"], "tasks");
    Ok(())
}

#[laravel::test]
async fn search_b22_l10_l11_l12_ar17_held_out_forms(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    for (title, q) in [
        ("مسؤول المشتريات", "مسئول المشتريات"),
        ("شؤون الموظفين", "شئون الموظفين"),
        ("تقرير المصروفات", "تقارير المصروفات"),
        ("تقارير المصروفات", "تقرير المصروفات"),
        ("الاجتماعات", "والاجتماعات"),
        ("المحاسبات", "المحاسب"),
        ("المدرسات", "مدرسة"),
        ("المحاسبون", "محاسب"),
    ] {
        let viewer = User::factory().scoped().create().await?;
        let target = notes_for(&viewer, title).await?;
        let hits = keyword(&app, &viewer, q).await?;
        assert_eq!(hits.first().map(|h| &h["id"]), Some(&json!(target.id)), "{q}");
    }
    for name in ["وليد سالم", "ليلى منصور", "بدر علي", "هالة حسن", "ليد سالم", "در علي"]
    {
        let person = Person::factory().named(name).create().await?;
        let hits = keyword(&app, &user, name).await?;
        assert_eq!(hits[0]["id"], json!(person.id));
    }
    Ok(())
}

#[laravel::test]
async fn search_b23_l01_l02_l18_l19_identifier_and_escaped_patterns(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    enable_semantic_search(&admin).await?;
    let committee = Committee::factory().create().await?;
    let _queue = queue::fake();
    let vectors = ai::fake_embeddings();
    for code in ["RES-2026-04", "RES-2026-040", "FIN-2026-02"] {
        let decision = app::actions::committees::create_decision(
            &admin,
            &committee,
            app::actions::committees::NewCommitteeDecision {
                reference_code: Some(code.into()),
                title: "Review".into(),
                rationale: None,
                decision_date: None,
                status: app::models::DecisionStatus::PendingImplementation,
                source_note_id: None,
            },
        )
        .await?
        .unwrap();
        let body = app
            .get(format!("{}?q=+{}+", route!(search::index)?, code.to_lowercase()))
            .acting_as(&admin)
            .await
            .assert_ok()
            .json();
        assert_eq!(body["hits"][0]["id"], json!(decision.id));
        assert_eq!(
            body["hits"][0]["href"],
            format!("/committees?view=all&panel={}", committee.id)
        );
    }
    let task = Task::factory().titled("Plan_50% Q3").create().await?;
    Task::factory().titled("PlanX500").create().await?;
    for q in ["50%25", "Plan_", "Q3"] {
        let hits = keyword(&app, &admin, q).await?;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0]["id"], json!(task.id));
    }
    for q in ["%5C%5C", "RES-2026-049", "Q", "ََّ", ""] {
        assert!(keyword(&app, &admin, q).await?.is_empty());
    }
    vectors.assert_nothing_generated();
    Ok(())
}

#[laravel::test]
async fn search_b23_l22_l23_l24_deterministic_limits(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    for index in 0..6 {
        Task::factory().titled("Pearl planning").create().await?;
        Person::factory().named("Pearl planning").create().await?;
        Note::factory().titled("Pearl planning").create().await?;
        let name = format!("Pearl planning {index}");
        create!(Committee {
            name: name.clone(),
            search_text: app::support::committees::search_text(&name, None, None)
        })
        .await?;
        create!(Kpi::factory().named("Pearl planning") {name:name.clone(), search_text:app::support::kpis::search_text(&name,None,None)}).await?;
    }
    let hits = keyword(&app, &user, "pearl").await?;
    assert_eq!(hits.len(), 20);
    for module in ["tasks", "people", "notes", "committees", "kpis"] {
        assert!(hits.iter().filter(|h| h["module"] == module).count() <= 5);
    }
    for limit in [1, 3, 20] {
        let body = app
            .get(format!("{}?q=pearl&limit={limit}", route!(search::index)?))
            .acting_as(&user)
            .await
            .assert_ok()
            .json();
        assert_eq!(body["hits"], json!(hits[..limit]));
    }
    for _ in 0..10 {
        assert_eq!(keyword(&app, &user, "pearl").await?, hits);
    }
    Ok(())
}

#[laravel::test]
async fn search_b22_ar18_fields_and_removal(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    for (field, query) in [("الماليه", "مالية"), ("مالية", "الماليه")] {
        let title = "Neutral";
        let task = create!(Task::factory().titled(title) {
            description:field, search_text:app::support::tasks::search_text(title,Some(field))
        })
        .await?;
        let note = create!(Note::factory().titled(title) {
            content:field, search_text:app::support::notes::search_text(title,Some(field),&[])
        })
        .await?;
        let person = create!(Person::factory().named(title) {
            role_title:field,search_text:app::support::people::search_text(title,[Some(field),None,None,None])
        })
        .await?;
        let committee_name = format!("{title} {field_len}", field_len = field.len());
        let committee = create!(Committee {
            name: committee_name.clone(),
            description: field,
            search_text: app::support::committees::search_text(&committee_name, Some(field), None)
        })
        .await?;
        let decision = app::actions::committees::create_decision(
            &user,
            &committee,
            app::actions::committees::NewCommitteeDecision {
                reference_code: Some(format!("TEST-{}", field.len())),
                title: title.into(),
                rationale: Some(field.into()),
                decision_date: None,
                status: app::models::DecisionStatus::PendingImplementation,
                source_note_id: None,
            },
        )
        .await?
        .unwrap();
        let kpi = create!(Kpi::factory().named(title) {
            category:field,search_text:app::support::kpis::search_text(title,Some(field),None)
        })
        .await?;
        let hits = keyword(&app, &user, query).await?;
        for id in [task.id, note.id, person.id, committee.id, decision.id, kpi.id] {
            let hit = hits.iter().find(|hit| hit["id"] == json!(id)).unwrap();
            if !hit["excerpt"].is_null() {
                assert_eq!(hit["excerpt"], field);
            }
        }
        app::actions::notes::change(
            &user,
            &note,
            app::actions::notes::EditNote {
                revision: note.revision,
                title: laravel::validation::Sometimes::Missing,
                content: laravel::validation::Sometimes::Present(None),
                note_type: laravel::validation::Sometimes::Missing,
                note_date: laravel::validation::Sometimes::Missing,
                committee_id: laravel::validation::Sometimes::Missing,
                tags: laravel::validation::Sometimes::Missing,
            },
        )
        .await?;
        assert!(
            !keyword(&app, &user, query)
                .await?
                .iter()
                .any(|hit| hit["id"] == json!(note.id))
        );
    }
    Ok(())
}

#[laravel::test]
async fn search_b23_s03_private_records_do_not_consume_the_limit(app: Application) -> laravel::Result<()> {
    let a = User::factory().scoped().create().await?;
    let b = User::factory().scoped().create().await?;
    let target = create!(Task::factory().titled("Staff training schedule"){created_by:a.id}).await?;
    for _ in 0..100 {
        create!(Task::factory().titled("Training"){created_by:b.id}).await?;
    }
    let url = format!("{}?q=training&limit=1", route!(search::index)?);
    let body = app.get(url.clone()).acting_as(&b).await.assert_ok().json();
    assert_eq!(body["hits"][0]["title"], "Training");
    let body = app.get(url).acting_as(&a).await.assert_ok().json();
    assert_eq!(body["hits"][0]["id"], json!(target.id));
    Ok(())
}

#[laravel::test]
async fn search_b23_l20_l21_exact_and_reordered_titles_survive_large_pools(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let exact = Task::factory().titled("إجراءات التأمين").create().await?;
    let reordered = Task::factory()
        .titled("Charter for seabird conservation")
        .create()
        .await?;
    for n in 1..=100 {
        let title = "اجراءات التامين";
        let description = "conservation charter";
        create!(Task::factory().titled(title) {
            description:description,search_text:app::support::tasks::search_text(title,Some(description))
        })
        .await?;
        if [25, 50, 100].contains(&n) {
            assert_eq!(keyword(&app, &user, "إجراءات التأمين").await?[0]["id"], json!(exact.id));
            assert_eq!(
                keyword(&app, &user, "conservation charter").await?[0]["id"],
                json!(reordered.id)
            );
        }
    }
    Ok(())
}

#[laravel::test]
async fn search_b22_ar17_ar20_unseen_article_gender_and_unrelated_neighbors(app: Application) -> laravel::Result<()> {
    let member = User::factory().scoped().create().await?;
    for title in ["الباحثات", "باحثة", "باحث", "البحر", "الحدائق", "مراقبات", "محاسبات"]
    {
        notes_for(&member, title).await?;
    }
    for (query, expected) in [
        ("للباحثات", "الباحثات"),
        ("والمراقبة", "مراقبات"),
        ("بالمحاسبة", "محاسبات"),
    ] {
        let hits = keyword(&app, &member, query).await?;
        assert_eq!(hits[0]["title"], expected);
        assert!(
            hits.iter()
                .all(|hit| hit["title"] != "البحر" && hit["title"] != "الحدائق")
        );
    }
    Ok(())
}

#[laravel::test]
async fn search_b23_typos_that_share_no_trigram_with_the_word(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    for title in ["Budget review", "Staff handbook", "Annual plans"] {
        Task::factory().titled(title).create().await?;
    }
    for (query, title) in [
        ("bugdet", "Budget review"),
        ("satff", "Staff handbook"),
        ("plxns", "Annual plans"),
        ("budet", "Budget review"),
        ("buddget", "Budget review"),
        ("handbokk", "Staff handbook"),
    ] {
        let hits = keyword(&app, &user, query).await?;
        assert_eq!(hits.len(), 1, "{query}");
        assert_eq!(hits[0]["title"], title, "{query}");
    }
    assert!(keyword(&app, &user, "bxdgxt").await?.is_empty());
    Ok(())
}

#[laravel::test]
async fn search_b01_two_character_codes_match_inside_longer_tokens(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    for (title, code) in [("Q4/2026 budget", "q4"), ("v2.1 rollout", "v2"), ("خطة ٢٤/٧", "24")] {
        let note = notes_for(&user, title).await?;
        let hits = keyword(&app, &user, code).await?;
        assert_eq!(hits.first().map(|hit| &hit["id"]), Some(&json!(note.id)), "{code}");
    }
    Ok(())
}

#[laravel::test]
async fn search_b22_an_attached_pronoun_still_ranks_the_title_above_a_body_match(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    create!(Task::factory().titled("خطة") { search_text: "خطة\nميزانيتها جاهزة".to_owned() }).await?;
    Task::factory().titled("ميزانية المشروع").create().await?;
    let hits = keyword(&app, &user, "ميزانيتها").await?;
    assert_eq!(hits[0]["title"], "ميزانية المشروع");
    Ok(())
}

#[laravel::test]
async fn search_b22_word_forms_in_titles_survive_many_body_matches(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    Task::factory().titled("تدريب الموظفين").create().await?;
    for _ in 0..15 {
        create!(Task::factory().titled("مهمة") { search_text: "مهمة\nملاحظة عن التدريب".to_owned() }).await?;
    }
    let hits = keyword(&app, &user, "التدريب").await?;
    assert_eq!(hits[0]["title"], "تدريب الموظفين");

    // A decision's title is on the second line, after its reference code.
    let committee = Committee::factory().named("اللجنة").create().await?;
    for number in 0..16 {
        let (title, rationale) = if number == 0 {
            ("اعتماد ميزانية", "")
        } else {
            ("قرار", "مراجعة الميزانية")
        };
        create!(CommitteeDecision {
            committee_id: committee.id,
            reference_code: format!("D-{number}"),
            title: title,
            decision_date: date(2026, 1, 1 + number),
            search_text: format!("d-{number}\n{title}\n{rationale}"),
            created_by: user.id,
            updated_by: user.id,
        })
        .await?;
    }
    let hits = keyword(&app, &user, "الميزانية").await?;
    assert!(hits[0]["title"].as_str().unwrap().ends_with("اعتماد ميزانية"));
    Ok(())
}

#[laravel::test]
async fn search_b26_native_digits_and_excerpts_after_vowel_marks(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let task = Task::factory().titled("خطة ٢٠٢٦").create().await?;
    for query in ["٢٠٢٦", "2026", "۲۰۲۶"] {
        assert_eq!(keyword(&app, &user, query).await?.len(), 1, "{query}");
    }

    // What the older normalization stored.
    db::table("tasks")
        .filter(Task::id.eq(task.id))
        .update(values! {search_text: "خطة \n"})
        .await?;
    db::transaction(async |tx| app::support::search::repair_native_digits(tx).await).await?;
    let repaired = Task::find_or_fail(task.id).await?;
    assert_eq!(repaired.search_text, "خطة 2026\n");
    assert_eq!(repaired.revision, task.revision);

    let content = format!("{}oceanography", "مُحَمَّدٌ ".repeat(80));
    create!(Note::factory().titled("Vocalised") { content: content, search_text: "vocalised\noceanography".to_owned() })
        .await?;
    let hits = keyword(&app, &user, "oceanography").await?;
    assert!(hits[0]["excerpt"].as_str().unwrap().contains("oceanography"));
    Ok(())
}

#[laravel::test]
async fn search_b26_the_repair_rebuilds_every_kind_of_record(_app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    Task::factory().titled("Task ٥").create().await?;
    Note::factory().titled("Note ٥").create().await?;
    Person::factory().named("Person ٥").create().await?;
    let committee = Committee::factory().named("Committee ٥").create().await?;
    Kpi::factory().named("Measure ٥").create().await?;
    create!(CommitteeDecision {
        committee_id: committee.id,
        reference_code: "D-١",
        title: "Decision ٥",
        rationale: "why ٢".to_owned(),
        decision_date: date(2026, 1, 1),
        search_text: "",
        created_by: user.id,
        updated_by: user.id,
    })
    .await?;
    for statement in [
        "UPDATE tasks SET description = 'body ١', search_text = ''",
        r#"UPDATE notes SET content = 'body ١', tags = '["tag٢"]', search_text = ''"#,
        "UPDATE people SET display_name = 'shown ١', organization = 'org ٢', role_title = 'role ٣', \
         email = 'four4@example.com', search_text = ''",
        "UPDATE committees SET description = 'about ١', ownership = 'owner ٢', search_text = ''",
        "UPDATE kpis SET category = 'group ١', notes = 'detail ٢', search_text = ''",
    ] {
        db::default_connection()?.query(statement).statement().await?;
    }

    db::transaction(async |tx| app::support::search::repair_native_digits(tx).await).await?;

    for (found, expected) in [
        (Task::query().first_or_fail().await?.search_text, "task 5\nbody 1"),
        (Note::query().first_or_fail().await?.search_text, "note 5\nbody 1\ntag2"),
        (
            Person::query().first_or_fail().await?.search_text,
            "person 5\nshown 1 org 2 role 3 four4@example.com",
        ),
        (
            Committee::query().first_or_fail().await?.search_text,
            "committee 5\nabout 1 owner 2",
        ),
        (
            Kpi::query().first_or_fail().await?.search_text,
            "measure 5\ngroup 1 detail 2",
        ),
        (
            CommitteeDecision::query().first_or_fail().await?.search_text,
            "d-1\ndecision 5\nwhy 2",
        ),
    ] {
        assert_eq!(found, expected);
    }
    Ok(())
}
