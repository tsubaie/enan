use app::support::tasks::{Band, band_of, normalize, search_text, today};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel::time::civil::date;

#[test]
fn tasks_b03_bands_follow_the_due_date() {
    let today = date(2026, 12, 3);

    assert_eq!(band_of(false, None, today, false), Some(Band::Nodate));
    assert_eq!(
        band_of(false, Some(date(2026, 12, 2)), today, false),
        Some(Band::Overdue)
    );
    assert_eq!(band_of(false, Some(today), today, false), Some(Band::Today));
    assert_eq!(band_of(false, Some(today), today, true), Some(Band::Overdue));
    assert_eq!(band_of(false, Some(date(2026, 12, 4)), today, false), Some(Band::Week));
    assert_eq!(band_of(false, Some(date(2026, 12, 10)), today, false), Some(Band::Week));
    assert_eq!(
        band_of(false, Some(date(2026, 12, 11)), today, false),
        Some(Band::Later)
    );
    assert_eq!(band_of(true, Some(date(2026, 12, 2)), today, false), None);
}

#[laravel::test]
async fn tasks_b03_today_turns_at_midnight_utc_by_default(app: Application) -> laravel::Result<()> {
    app.travel_to(date(2026, 12, 3).at(23, 59, 59, 0).in_tz("UTC")?);
    assert_eq!(today()?, date(2026, 12, 3));

    app.travel(1.seconds());
    assert_eq!(today()?, date(2026, 12, 4));

    Ok(())
}

#[test]
fn tasks_b06_search_text_folds_case_and_arabic_forms() {
    assert_eq!(normalize("Call The BANK"), "call the bank");
    assert_eq!(normalize("إِجْتِمَاعُ الأُسْبُوعِ"), "اجتماع الاسبوع");
    assert_eq!(normalize("مستشفــى"), "مستشفي");
    assert_eq!(normalize("ﻻ Ｆｕｌｌ"), "لا full");
    assert_eq!(search_text("Title", Some("Body")), "title\nbody");
    assert_eq!(search_text("Title", None), "title\n");
}
