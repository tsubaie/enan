use super::*;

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
