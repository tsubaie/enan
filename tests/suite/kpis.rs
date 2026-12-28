use app::http::handlers::{kpi_orders, kpi_restorations, kpis, sessions};
use app::models::{AuditEntry, Direction, Frequency, Kpi, KpiReading, KpiTarget, Objective, Person, User};
use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::testing::prelude::*;
use laravel::time::civil::{Date, date};

const OP: &str = "0195c1f0-0000-7000-8000-000000000001";

fn list(query: &str) -> laravel::Result<String> {
    Ok(format!("{}?{query}", route!(kpis::index)?))
}

/// 10 August 2026: the third quarter.
fn in_august(app: &Application) -> laravel::Result<()> {
    app.travel_to(date(2026, 8, 10).at(12, 0, 0, 0).in_tz("UTC")?);

    Ok(())
}

async fn read(kpi: &Kpi, day: Date, value: &str) -> laravel::Result<KpiReading> {
    create!(KpiReading {
        kpi_id: kpi.id,
        reading_date: day,
        value: value.parse::<Decimal>()?,
    })
    .await
}

async fn aim(kpi: &Kpi, year: i32, period: i32, value: &str) -> laravel::Result<KpiTarget> {
    create!(KpiTarget {
        kpi_id: kpi.id,
        year: year,
        period: period,
        target_value: value.parse::<Decimal>()?,
    })
    .await
}

async fn reloaded(kpi: &Kpi) -> laravel::Result<Kpi> {
    Kpi::query().filter(Kpi::id.eq(kpi.id)).first_or_fail().await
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
async fn a_guest_is_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    let kpi = Kpi::factory().create().await?;

    app.get(route!(kpis::index)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(kpis::store)?)
        .form([("name", "Revenue")])
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.patch(route!(kpis::update, &kpi)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.delete(route!(kpis::destroy, &kpi)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.post(route!(kpi_restorations::store, &kpi)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.put(route!(kpi_orders::update)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);

    assert_eq!(Kpi::query().count().await?, 1);
    assert_eq!(reloaded(&kpi).await?.revision, 1);

    Ok(())
}

#[laravel::test]
async fn kpis_b01_each_kpi_carries_the_status_worked_out_today(app: Application) -> laravel::Result<()> {
    in_august(&app)?;
    let user = User::factory().create().await?;

    let on = Kpi::factory().named("A on").create().await?;
    read(&on, date(2026, 8, 1), "100").await?;
    aim(&on, 2026, 3, "100").await?;

    let near = Kpi::factory().named("B near").create().await?;
    read(&near, date(2026, 7, 1), "90").await?;
    aim(&near, 2026, 3, "100").await?;

    let off = Kpi::factory()
        .named("C off")
        .direction(Direction::Lower)
        .create()
        .await?;
    read(&off, date(2026, 7, 1), "150").await?;
    aim(&off, 2026, 3, "100").await?;

    let stale = Kpi::factory().named("D stale").create().await?;
    read(&stale, date(2026, 1, 15), "90").await?;

    Kpi::factory().named("E empty").create().await?;

    let unplanned = Kpi::factory().named("F unplanned").create().await?;
    read(&unplanned, date(2026, 8, 2), "5").await?;
    // KPIS-B09: a reading dated after today is not the current one.
    read(&unplanned, date(2026, 9, 2), "999").await?;

    Kpi::factory().named("G gone").trashed().create().await?;

    app.get(list("sort=name")?)
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("kpis/Index")
        .has_count("kpis.data", 6)
        .equals("kpis.data.0.meta.status", "on_target")
        .equals("kpis.data.0.meta.achievement", 1.0)
        .equals("kpis.data.1.meta.status", "near_target")
        .equals("kpis.data.1.meta.value", 90.0)
        .equals("kpis.data.2.meta.status", "off_target")
        .equals("kpis.data.3.meta.status", "stale")
        .equals("kpis.data.3.meta.value", 90.0)
        .equals("kpis.data.3.meta.current", 90.0)
        .equals("kpis.data.4.meta.status", "no_data")
        .equals("kpis.data.5.meta.status", "no_target")
        .equals("kpis.data.5.meta.current", 5.0)
        .equals("counts.all", 6)
        .equals("counts.attention", 3)
        .equals("counts.on_target", 1)
        .equals("counts.near_target", 1)
        .equals("counts.off_target", 1)
        .equals("counts.no_data", 1)
        .equals("counts.stale", 1)
        .equals("counts.no_target", 1)
        .equals("counts.trash", 1)
        .equals("filters.view", "all")
        .equals("messages.kpis.title", "KPIs");

    // KPIS-B07: needs attention is off target, stale and no data; status order is by severity.
    app.get(list("view=attention&sort=status")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("kpis.data", 3)
        // KPIS-B34: the sidebar carries the same count.
        .equals("nav.kpis", 3)
        .equals("kpis.data.0.name", "C off")
        .equals("kpis.data.1.name", "D stale")
        .equals("kpis.data.2.name", "E empty");

    app.get(list("view=trash")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("kpis.data", 1)
        .equals("kpis.data.0.name", "G gone");

    Ok(())
}

#[laravel::test]
async fn kpis_b07_the_scorecard_is_filed_by_objective_and_narrowed_by_facets(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let growth = Objective::factory().named("Growth").placed(1).create().await?;
    let quality = Objective::factory().named("Quality").placed(0).create().await?;
    let archived = Objective::factory().named("Old").placed(2).trashed().create().await?;
    let owner = Person::factory().named("Amal").assignable().create().await?;

    Kpi::factory().named("Unfiled").placed(0).create().await?;
    Kpi::factory()
        .named("Revenue")
        .serving(&growth)
        .placed(1)
        .create()
        .await?;
    Kpi::factory()
        .named("Defects")
        .serving(&quality)
        .filed("Finance")
        .owned_by(&owner)
        .placed(2)
        .create()
        .await?;
    Kpi::factory()
        .named("Legacy")
        .serving(&archived)
        .placed(3)
        .create()
        .await?;

    app.get(route!(kpis::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("kpis.data.0.name", "Defects")
        .equals("kpis.data.0.objective_name", "Quality")
        .equals("kpis.data.0.owner.name", "Amal")
        .equals("kpis.data.1.name", "Revenue")
        // KPIS-B06: a deleted objective keeps its KPIs, marked archived.
        .equals("kpis.data.2.name", "Legacy")
        .equals("kpis.data.2.objective_deleted", true)
        .equals("kpis.data.3.name", "Unfiled")
        .has_count("objectives", 2)
        .equals("objectives.0.name", "Quality")
        .equals("categories.0", "Finance");

    for (query, name) in [
        (format!("objective={}", growth.id), "Revenue"),
        ("objective=none".to_owned(), "Unfiled"),
        ("category=Finance".to_owned(), "Defects"),
        (format!("owner={}", owner.id), "Defects"),
        ("q=reven".to_owned(), "Revenue"),
    ] {
        app.get(list(&query)?)
            .acting_as(&user)
            .await
            .assert_inertia()
            .has_count("kpis.data", 1)
            .equals("kpis.data.0.name", name)
            .equals("counts.all", 1);
    }

    // An unknown view or sort is read as none, as the other lists do.
    app.get(list("view=nonsense&sort=nonsense&objective=nonsense")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("kpis.data", 4)
        .equals("filters.view", "all");

    Ok(())
}

#[laravel::test]
async fn kpis_b26_the_page_can_be_read_against_the_previous_period(app: Application) -> laravel::Result<()> {
    in_august(&app)?;
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().named("Revenue").create().await?;

    read(&kpi, date(2026, 5, 20), "50").await?;
    read(&kpi, date(2026, 8, 1), "100").await?;
    aim(&kpi, 2026, 2, "100").await?;
    aim(&kpi, 2026, 3, "100").await?;

    app.get(list("period=previous")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("kpis.data.0.meta.status", "off_target")
        .equals("kpis.data.0.meta.value", 50.0)
        .equals("kpis.data.0.meta.effective_target_period.period", 2)
        .equals("counts.off_target", 1)
        .equals("counts.on_target", 0)
        .equals("filters.period", "previous");

    Ok(())
}

#[laravel::test]
async fn kpis_b26_previous_period_carries_forward_readings_older_than_last_year(
    app: Application,
) -> laravel::Result<()> {
    app.travel_to(date(2026, 2, 15).at(12, 0, 0, 0).in_tz("UTC")?);
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().named("Annual NPS").create().await?;

    // Readings skip 2025 completely: 2024 is before `since` (2025-01-01), while 2026 is after Q4 2025.
    read(&kpi, date(2024, 11, 10), "72").await?;
    read(&kpi, date(2026, 1, 20), "85").await?;
    aim(&kpi, 2025, 4, "80").await?;

    app.get(list("period=previous")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("kpis.data.0.meta.status", "near_target")
        .equals("kpis.data.0.meta.value", 72.0)
        .equals("counts.near_target", 1)
        .equals("counts.no_data", 0);

    Ok(())
}

#[laravel::test]
async fn kpis_b03_the_record_carries_its_readings_targets_and_three_periods(app: Application) -> laravel::Result<()> {
    in_august(&app)?;
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().named("Revenue").create().await?;

    read(&kpi, date(2026, 5, 20), "50").await?;
    read(&kpi, date(2026, 8, 1), "90").await?;
    read(&kpi, date(2026, 9, 1), "95").await?;
    aim(&kpi, 2026, 2, "100").await?;
    aim(&kpi, 2026, 3, "100").await?;
    // KPIS-I02: a period a quarterly KPI does not have is never shown.
    aim(&kpi, 2026, 7, "100").await?;

    app.get(list(&format!("panel={}", kpi.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("detail.name", "Revenue")
        .equals("detail.meta.status", "near_target")
        .equals("detail.meta.percent_change", 0.8)
        .has_count("detail.readings", 3)
        .equals("detail.readings.0.future", true)
        .equals("detail.readings.1.value", 90.0)
        .has_count("detail.targets", 2)
        .has_count("detail.periods", 3)
        .equals("detail.periods.0.status", "off_target")
        .equals("detail.periods.1.status", "near_target")
        .equals("detail.periods.2.status", "no_target")
        .equals("detail.periods.2.value", 90.0)
        // KPIS-B05: each period that holds a reading up to today, against its own target.
        .has_count("detail.history", 2)
        .equals("detail.history.0.status", "off_target")
        .equals("detail.history.1.status", "near_target");

    Ok(())
}

#[laravel::test]
async fn kpis_b08_a_kpi_is_created_with_its_definition(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let objective = Objective::factory().create().await?;
    let gone = Objective::factory().trashed().create().await?;
    let stranger = Person::factory().create().await?;

    app.post(route!(kpis::store)?)
        .acting_as(&user)
        .form([("name", "")])
        .await
        .assert_invalid(&["name"]);
    app.post(route!(kpis::store)?)
        .acting_as(&user)
        .json(json!({"name": "Revenue", "unit": "tons"}))
        .await
        .assert_invalid(&["unit"]);
    app.post(route!(kpis::store)?)
        .acting_as(&user)
        .json(json!({"name": "Revenue", "objective_id": gone.id, "owner_id": stranger.id}))
        .await
        .assert_invalid(&["objective_id", "owner_id"]);
    assert_eq!(Kpi::query().count().await?, 0);

    app.post(route!(kpis::store)?)
        .acting_as(&user)
        .json(json!({
            "name": "Revenue",
            "unit": "sar",
            "direction": "higher",
            "frequency": "monthly",
            "category": "Finance",
            "objective_id": objective.id,
            "owner_id": "",
            "notes": "Booked revenue",
            "reminders_enabled": "true",
        }))
        .await
        .assert_redirect();

    let kpi = Kpi::query().first_or_fail().await?;

    assert_eq!(kpi.name, "Revenue");
    assert_eq!(kpi.objective_id, Some(objective.id));
    assert_eq!(kpi.created_by, Some(user.id));
    assert!(kpi.reminders_enabled);
    assert!(kpi.search_text.contains("finance"));
    assert!(audited(&kpi).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn kpis_b08_a_save_writes_only_the_fields_it_carries(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().named("Revenue").create().await?;

    app.patch(route!(kpis::update, &kpi)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "name": ""}))
        .await
        .assert_invalid(&["name"]);
    app.patch(route!(kpis::update, &kpi)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "direction": "lower", "category": "Finance", "reminders_enabled": false}))
        .await
        .assert_redirect();
    // A stale revision changes nothing.
    app.patch(route!(kpis::update, &kpi)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "name": "Late"}))
        .await
        .assert_invalid(&["revision"]);

    let saved = reloaded(&kpi).await?;

    assert_eq!(saved.name, "Revenue");
    assert_eq!(saved.direction, Direction::Lower);
    assert_eq!(saved.category.as_deref(), Some("Finance"));
    assert!(!saved.reminders_enabled);
    assert_eq!(saved.revision, 2);
    // One save's entries are written in the same instant, so their order is not part of the claim.
    let mut changed = audited(&kpi).await?;
    changed.sort();
    assert_eq!(
        changed,
        ["kpi.category_changed", "kpi.direction_changed", "kpi.reminders_changed"]
    );

    Ok(())
}

#[laravel::test]
async fn kpis_i03_deleting_hides_the_readings_and_targets_and_restoring_reveals_them(
    app: Application,
) -> laravel::Result<()> {
    in_august(&app)?;
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().create().await?;
    let reading = read(&kpi, date(2026, 8, 1), "90").await?;
    aim(&kpi, 2026, 3, "100").await?;
    let live = async || {
        Ok::<_, laravel::Error>((
            KpiReading::query().filter(KpiReading::live()).count().await?,
            KpiTarget::query().filter(KpiTarget::live()).count().await?,
        ))
    };

    app.delete(route!(kpis::destroy, &kpi)?)
        .acting_as(&user)
        .json(json!({"revision": 1}))
        .await
        .assert_invalid(&["op"]);
    app.delete(route!(kpis::destroy, &kpi)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect();

    assert!(reloaded(&kpi).await?.deleted_at.is_some());
    assert_eq!(live().await?, (0, 0));

    // In the trash it is still read with the readings and targets its deletion hid.
    app.get(list(&format!("view=trash&panel={}", kpi.id))?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("kpis.data.0.meta.current", 90.0)
        .has_count("detail.readings", 1)
        .has_count("detail.targets", 1);

    // A KPI in the trash is read, not written.
    app.patch(route!(kpis::update, &kpi)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "name": "Changed"}))
        .await
        .assert_forbidden();

    app.post(route!(kpi_restorations::store, &kpi)?)
        .acting_as(&user)
        .json(json!({"revision": 2, "op": OP}))
        .await
        .assert_redirect();

    assert!(reloaded(&kpi).await?.deleted_at.is_none());
    assert_eq!(live().await?, (1, 1));
    assert_eq!(audited(&kpi).await?, ["kpi.deleted", "kpi.restored"]);
    assert_eq!(
        KpiReading::query()
            .filter(KpiReading::id.eq(reading.id))
            .first_or_fail()
            .await?
            .deleted_op_id,
        None
    );

    Ok(())
}

#[laravel::test]
async fn kpis_b27_moved_kpis_take_the_places_they_held(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = Kpi::factory().placed(0).create().await?;
    let second = Kpi::factory().placed(1).create().await?;
    let third = Kpi::factory().placed(2).create().await?;
    let gone = Kpi::factory().placed(3).trashed().create().await?;

    app.put(route!(kpi_orders::update)?)
        .acting_as(&user)
        .json(json!({"ids": []}))
        .await
        .assert_invalid(&["ids"]);
    app.put(route!(kpi_orders::update)?)
        .acting_as(&user)
        .json(json!({"ids": [first.id, gone.id]}))
        .await
        .assert_invalid(&["ids"]);
    app.put(route!(kpi_orders::update)?)
        .acting_as(&user)
        .json(json!({"ids": [third.id, first.id]}))
        .await
        .assert_redirect();

    assert_eq!(reloaded(&third).await?.sort_order, 0);
    assert_eq!(reloaded(&second).await?.sort_order, 1);
    assert_eq!(reloaded(&first).await?.sort_order, 2);

    Ok(())
}

#[laravel::test]
async fn kpis_b01_a_status_reads_the_latest_reading_and_the_period_before_however_old(
    app: Application,
) -> laravel::Result<()> {
    in_august(&app)?;
    let user = User::factory().create().await?;
    let removed = async |kpi: &Kpi, day: Date| {
        let reading = read(kpi, day, "999").await?;
        KpiReading::query()
            .filter(KpiReading::id.eq(reading.id))
            .update()
            .deleted_at(Some(laravel::now()))
            .await?;
        Ok::<_, laravel::Error>(())
    };

    // Unread since 2023: still stale at its last reading, not at an older one or a removed newer one.
    let long = Kpi::factory().named("A long").create().await?;
    read(&long, date(2022, 5, 1), "40").await?;
    read(&long, date(2023, 3, 1), "70").await?;
    removed(&long, date(2024, 2, 1)).await?;

    let steady = Kpi::factory().named("B steady").create().await?;
    read(&steady, date(2024, 11, 1), "1").await?;
    read(&steady, date(2026, 5, 1), "100").await?;
    read(&steady, date(2026, 8, 1), "110").await?;
    aim(&steady, 2026, 3, "100").await?;

    // An annual KPI's period before is all of last year.
    let annual = Kpi::factory()
        .named("C annual")
        .frequency(Frequency::Annual)
        .create()
        .await?;
    read(&annual, date(2025, 1, 1), "50").await?;
    read(&annual, date(2026, 3, 1), "60").await?;

    // KPIS-I03: in the trash, what its deletion hid is read; a reading removed before it is not.
    let gone = Kpi::factory().named("D gone").create().await?;
    read(&gone, date(2023, 3, 1), "30").await?;
    removed(&gone, date(2024, 2, 1)).await?;
    app.delete(route!(kpis::destroy, &gone)?)
        .acting_as(&user)
        .json(json!({"revision": 1, "op": OP}))
        .await
        .assert_redirect();

    app.get(list("sort=name")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .has_count("kpis.data", 3)
        .equals("kpis.data.0.meta.status", "stale")
        .equals("kpis.data.0.meta.current", 70.0)
        .equals("kpis.data.0.meta.current_date", "2023-03-01")
        .equals("kpis.data.1.meta.status", "on_target")
        .equals("kpis.data.1.meta.percent_change", 0.1)
        .equals("kpis.data.2.meta.percent_change", 0.2);

    app.get(list("view=trash")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("kpis.data.0.meta.status", "stale")
        .equals("kpis.data.0.meta.current", 30.0);

    Ok(())
}

#[laravel::test]
async fn kpis_b07_attention_orders_inside_each_objective_and_change_puts_the_largest_first(
    app: Application,
) -> laravel::Result<()> {
    in_august(&app)?;
    let user = User::factory().create().await?;
    let growth = Objective::factory().named("Growth").placed(0).create().await?;
    let quality = Objective::factory().named("Quality").placed(1).create().await?;
    // Named so that the order by name is the opposite of the one asserted.
    let on = Kpi::factory().named("A on").serving(&growth).create().await?;
    let off = Kpi::factory().named("B off").serving(&growth).create().await?;
    Kpi::factory().named("C empty").serving(&quality).create().await?;

    read(&on, date(2026, 5, 20), "80").await?;
    read(&on, date(2026, 8, 1), "100").await?;
    aim(&on, 2026, 3, "100").await?;
    read(&off, date(2026, 5, 20), "5").await?;
    read(&off, date(2026, 8, 1), "10").await?;
    aim(&off, 2026, 3, "100").await?;

    // The worst first under its own objective; an empty measure of the next objective stays under it.
    app.get(list("sort=attention")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("kpis.data.0.name", "B off")
        .equals("kpis.data.1.name", "A on")
        .equals("kpis.data.2.name", "C empty");
    // The largest move first, and a measure with no period before to move from last.
    app.get(list("sort=change")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("kpis.data.0.name", "B off")
        .equals("kpis.data.0.meta.percent_change", 1.0)
        .equals("kpis.data.1.name", "A on")
        .equals("kpis.data.1.meta.percent_change", 0.25)
        .equals("kpis.data.2.name", "C empty");

    Ok(())
}

#[laravel::test]
async fn kpis_b26_attention_ranks_by_todays_reading_under_a_compared_period(app: Application) -> laravel::Result<()> {
    in_august(&app)?;
    let user = User::factory().create().await?;
    let recovered = Kpi::factory().named("A recovered").create().await?;
    let slipped = Kpi::factory().named("B slipped").create().await?;

    for kpi in [&recovered, &slipped] {
        aim(kpi, 2026, 2, "100").await?;
        aim(kpi, 2026, 3, "100").await?;
    }
    read(&recovered, date(2026, 5, 20), "10").await?;
    read(&recovered, date(2026, 8, 1), "100").await?;
    read(&slipped, date(2026, 5, 20), "100").await?;
    read(&slipped, date(2026, 8, 1), "10").await?;

    app.get(list("period=previous&sort=attention")?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("kpis.data.0.name", "B slipped")
        .equals("kpis.data.0.meta.status", "on_target")
        .equals("kpis.data.1.name", "A recovered");

    Ok(())
}

#[laravel::test]
async fn the_demonstration_scorecard_has_eight_kpis_in_every_status(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    in_august(&app)?;
    app.seed(app::seeders::kpis).await;
    // A second run adds nothing.
    app.seed(app::seeders::kpis).await;

    app.get(route!(kpis::index)?)
        .acting_as(&user)
        .await
        .assert_inertia()
        .equals("counts.all", 8)
        .equals("counts.on_target", 3)
        .equals("counts.near_target", 2)
        .equals("counts.off_target", 1)
        .equals("counts.no_target", 1)
        .equals("counts.stale", 1);

    Ok(())
}

#[laravel::test]
async fn partial_reloads_return_only_requested_kpi_props(app: Application) -> laravel::Result<()> {
    in_august(&app)?;
    let user = User::factory().create().await?;
    let kpi = Kpi::factory().named("On-time delivery").create().await?;
    read(&kpi, date(2026, 8, 1), "95").await?;
    aim(&kpi, 2026, 3, "100").await?;

    let page = app.get(route!(kpis::index)?).acting_as(&user).await.assert_inertia();

    page.has_count("kpis.data", 1).equals("counts.all", 1);

    // Filter/search/poll partial reloads request both `kpis` and `counts` together.
    page.reload_only(&["kpis", "counts"])
        .await
        .has_count("kpis.data", 1)
        .equals("counts.all", 1)
        .missing("objectives");

    // Partial reloads asking for only `counts` or only `kpis` still work independently.
    page.reload_only(&["counts"])
        .await
        .equals("counts.all", 1)
        .missing("kpis");

    page.reload_only(&["kpis"])
        .await
        .has_count("kpis.data", 1)
        .missing("counts");

    Ok(())
}

#[laravel::test]
async fn kpis_b09_a_reading_from_before_1900_is_refused(app: Application) -> laravel::Result<()> {
    let user = User::factory().admin().create().await?;
    let kpi = Kpi::factory().create().await?;
    in_august(&app)?;

    for (day, kept) in [("0026-08-01", 0), ("1899-12-31", 0), ("1900-01-01", 1)] {
        app.post(route!(app::http::handlers::kpi_readings::store, &kpi)?)
            .acting_as(&user)
            .json(json!({ "reading_date": day, "value": 5 }))
            .await;

        assert_eq!(KpiReading::query().count().await?, kept, "{day}");
    }

    Ok(())
}
