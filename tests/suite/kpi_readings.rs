use app::http::handlers::{kpi_readings, kpi_targets, sessions};
use app::models::{AuditEntry, Frequency, Kpi, KpiReading, KpiTarget, User};
use laravel::testing::prelude::*;

fn readings(kpi: &Kpi) -> String {
    route!(kpi_readings::store, kpi).expect("kpi_readings::store route")
}

fn reading(kpi: &Kpi, reading: &KpiReading) -> String {
    route!(kpi_readings::update, kpi, reading).expect("kpi_readings::update route")
}

async fn live(kpi: &Kpi) -> laravel::Result<Vec<KpiReading>> {
    KpiReading::query()
        .filter(KpiReading::kpi_id.eq(kpi.id) & KpiReading::live())
        .order_by(KpiReading::reading_date)
        .get()
        .await
}

async fn targets(kpi: &Kpi) -> laravel::Result<Vec<(i32, i32, String)>> {
    let rows = KpiTarget::query()
        .filter(KpiTarget::kpi_id.eq(kpi.id) & KpiTarget::live())
        .order_by(KpiTarget::year)
        .order_by(KpiTarget::period)
        .get()
        .await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            (
                row.year,
                row.period,
                row.target_value.to_f64().unwrap_or_default().to_string(),
            )
        })
        .collect())
}

async fn audited(kpi: &Kpi) -> laravel::Result<Vec<String>> {
    let entries = AuditEntry::query()
        .filter(AuditEntry::subject_id.eq(kpi.id))
        .order_by(AuditEntry::id)
        .get()
        .await?;

    Ok(entries.into_iter().map(|entry| entry.action).collect())
}

#[laravel::test]
async fn a_guest_cannot_write_readings_or_targets(app: Application) -> laravel::Result<()> {
    let kpi = Kpi::factory().create().await?;

    let missing = "0195c1f0-0000-7000-8000-000000000001";

    app.post(route!(kpi_readings::store, &kpi)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.patch(route!(kpi_readings::update, &kpi, missing)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(route!(kpi_readings::destroy, &kpi, missing)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.put(route!(kpi_targets::update, &kpi)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(KpiReading::query().count().await?, 0);
    assert_eq!(KpiTarget::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn kpis_b09_a_reading_is_recorded_and_a_taken_date_is_refused_until_overwritten(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().create().await?;

    app.post(route!(kpi_readings::store, &kpi)?)
        .acting_as(&user)
        .json(json!({"reading_date": "not a day", "value": "many"}))
        .await
        .assert_invalid(&["reading_date", "value"]);
    app.post(route!(kpi_readings::store, &kpi)?)
        .acting_as(&user)
        .json(json!({"reading_date": "2026-08-01", "value": 12.5, "note": "first"}))
        .await
        .assert_redirect();
    // KPIS-I01: one live reading a KPI a date.
    app.post(route!(kpi_readings::store, &kpi)?)
        .acting_as(&user)
        .json(json!({"reading_date": "2026-08-01", "value": 20}))
        .await
        .assert_invalid(&["reading_date"]);

    let kept = live(&kpi).await?;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].value.to_f64(), Some(12.5));

    app.post(route!(kpi_readings::store, &kpi)?)
        .acting_as(&user)
        .json(json!({"reading_date": "2026-08-01", "value": "20", "note": "", "overwrite": "true"}))
        .await
        .assert_redirect();

    let kept = live(&kpi).await?;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].value.to_f64(), Some(20.0));
    assert_eq!(kept[0].note, None);
    assert_eq!(kept[0].revision, 2);
    assert_eq!(audited(&kpi).await?, ["kpi.reading_added", "kpi.reading_changed"]);

    Ok(())
}

#[laravel::test]
async fn kpis_b09_a_reading_is_corrected_in_place_and_removed(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().create().await?;
    let other = Kpi::factory().create().await?;

    app.post(route!(kpi_readings::store, &kpi)?)
        .acting_as(&user)
        .json(json!({"reading_date": "2026-08-01", "value": 10}))
        .await
        .assert_redirect();
    let row = live(&kpi).await?.remove(0);

    app.patch(reading(&kpi, &row))
        .acting_as(&user)
        .json(json!({"note": "x"}))
        .await
        .assert_invalid(&["revision"]);
    // A reading is only reached through its own KPI.
    app.patch(reading(&other, &row))
        .acting_as(&user)
        .json(json!({"revision": 1, "note": "x"}))
        .await
        .assert_not_found();
    app.patch(reading(&kpi, &row))
        .acting_as(&user)
        .json(json!({"revision": 1, "note": "Audited figure"}))
        .await
        .assert_redirect();
    app.patch(reading(&kpi, &row))
        .acting_as(&user)
        .json(json!({"revision": 1, "note": "Late"}))
        .await
        .assert_invalid(&["revision"]);

    let saved = live(&kpi).await?.remove(0);
    assert_eq!(saved.note.as_deref(), Some("Audited figure"));
    assert_eq!(saved.value.to_f64(), Some(10.0));

    app.delete(reading(&kpi, &row)).acting_as(&user).await.assert_redirect();
    app.delete(reading(&kpi, &row)).acting_as(&user).await.assert_redirect();

    assert!(live(&kpi).await?.is_empty());
    assert_eq!(
        audited(&kpi).await?,
        ["kpi.reading_added", "kpi.reading_changed", "kpi.reading_removed"]
    );

    // The date is free again once its reading is removed.
    app.post(route!(kpi_readings::store, &kpi)?)
        .acting_as(&user)
        .json(json!({"reading_date": "2026-08-01", "value": 11}))
        .await
        .assert_redirect();
    assert_eq!(live(&kpi).await?.len(), 1);

    Ok(())
}

#[laravel::test]
async fn kpis_b08_a_years_targets_are_set_changed_and_taken_back_in_one_write(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().frequency(Frequency::Quarterly).create().await?;
    let targets_url = route!(kpi_targets::update, &kpi)?;
    let put = |body| app.put(&targets_url).acting_as(&user).json(body);

    put(json!({"items": []})).await.assert_invalid(&["items"]);
    put(json!({"items": [{"year": 2026, "period": 0, "target_value": 1}]}))
        .await
        .assert_invalid(&["items.0.period"]);
    // KPIS-I02: a quarterly KPI has no period 5.
    put(json!({"items": [{"year": 2026, "period": 5, "target_value": 1}]}))
        .await
        .assert_invalid(&["items"]);
    assert!(targets(&kpi).await?.is_empty());

    put(json!({"items": [
        {"year": 2026, "period": 1, "target_value": 100},
        {"year": 2026, "period": 2, "target_value": 110.5},
        {"year": 2026, "period": 3, "target_value": null},
    ]}))
    .await
    .assert_redirect();
    put(json!({"items": [
        {"year": 2026, "period": 1, "target_value": 120},
        {"year": 2026, "period": 2, "target_value": null},
    ]}))
    .await
    .assert_redirect();

    // The same year sent again changes nothing, so History gains no entry.
    put(json!({"items": [
        {"year": 2026, "period": 1, "target_value": 120},
        {"year": 2026, "period": 2, "target_value": null},
    ]}))
    .await
    .assert_redirect();

    assert_eq!(targets(&kpi).await?, [(2026, 1, "120".to_owned())]);
    assert_eq!(KpiTarget::query().count().await?, 2);
    assert_eq!(audited(&kpi).await?, ["kpi.targets_changed", "kpi.targets_changed"]);

    Ok(())
}

#[laravel::test]
async fn kpis_i03_a_kpi_in_the_trash_takes_no_reading_and_no_target(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().create().await?;

    app.post(readings(&kpi))
        .acting_as(&user)
        .json(json!({"reading_date": "2026-08-01", "value": 10}))
        .await
        .assert_redirect();
    let row = live(&kpi).await?.remove(0);
    Kpi::query()
        .filter(Kpi::id.eq(kpi.id))
        .update()
        .deleted_at(laravel::now())
        .await?;

    app.post(readings(&kpi))
        .acting_as(&user)
        .json(json!({"reading_date": "2026-08-02", "value": 11}))
        .await
        .assert_forbidden();
    app.patch(reading(&kpi, &row))
        .acting_as(&user)
        .json(json!({"revision": 1, "note": "late"}))
        .await
        .assert_forbidden();
    app.delete(reading(&kpi, &row))
        .acting_as(&user)
        .await
        .assert_forbidden();
    app.put(route!(kpi_targets::update, &kpi)?)
        .acting_as(&user)
        .json(json!({"items": [{"year": 2026, "period": 1, "target_value": 1}]}))
        .await
        .assert_forbidden();

    assert_eq!(live(&kpi).await?.len(), 1);
    assert!(targets(&kpi).await?.is_empty());

    Ok(())
}
