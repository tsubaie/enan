use app::models::{Direction, Frequency};
use app::support::kpis::{
    Facts, MeasuredAt, Period, Point, Status, Target, Thresholds, achievement, effective_target, percent_change, status,
};
use laravel::numeric::Decimal;
use laravel::time::civil::{Date, date};

fn dec(value: &str) -> Decimal {
    value.parse().expect("valid decimal")
}

fn facts(direction: Direction, readings: &[(Date, &str)], targets: &[(i32, i32, &str)]) -> Facts {
    Facts {
        direction,
        frequency: Frequency::Quarterly,
        readings: readings
            .iter()
            .map(|&(date, value)| Point {
                date,
                value: dec(value),
            })
            .collect(),
        targets: targets
            .iter()
            .map(|&(year, period, value)| Target {
                year,
                period,
                value: dec(value),
            })
            .collect(),
    }
}

fn at(today: Date) -> MeasuredAt {
    MeasuredAt {
        today,
        thresholds: Thresholds::default(),
        offset: 0,
    }
}

fn read(direction: Direction, current: &str, target: &str) -> Status {
    let today = date(2026, 8, 10);
    let current = Point {
        date: today,
        value: dec(current),
    };
    let target = dec(target);

    status(
        Some(&current),
        Some(&target),
        direction,
        Frequency::Quarterly,
        &Thresholds::default(),
        today,
    )
}

#[test]
fn kpis_a01_the_bands_are_read_in_the_direction_the_kpi_moves() {
    assert_eq!(read(Direction::Higher, "99", "100"), Status::OnTarget);
    assert_eq!(read(Direction::Higher, "98.9999", "100"), Status::NearTarget);
    assert_eq!(read(Direction::Higher, "85", "100"), Status::NearTarget);
    assert_eq!(read(Direction::Higher, "84", "100"), Status::OffTarget);
    assert_eq!(read(Direction::Lower, "101", "100"), Status::OnTarget);
    assert_eq!(read(Direction::Lower, "118", "100"), Status::NearTarget);
    assert_eq!(read(Direction::Lower, "119", "100"), Status::OffTarget);
}

#[test]
fn kpis_a03_a_zero_target_or_differing_signs_have_no_near_band() {
    assert_eq!(read(Direction::Lower, "0", "0"), Status::OnTarget);
    assert_eq!(read(Direction::Lower, "3", "0"), Status::OffTarget);
    assert_eq!(read(Direction::Higher, "-5", "10"), Status::OffTarget);
    assert_eq!(read(Direction::Higher, "0", "10"), Status::OffTarget);
    // Both negative: a loss of 12 against a planned loss of 10 is worse, not better.
    assert_eq!(read(Direction::Higher, "-12", "-10"), Status::OffTarget);
    assert_eq!(read(Direction::Higher, "-10", "-10"), Status::OnTarget);
    assert_eq!(achievement(Some(&dec("3")), Some(&dec("0")), Direction::Lower), None);
    assert_eq!(achievement(Some(&dec("0")), Some(&dec("5")), Direction::Higher), None);
}

#[test]
fn kpis_a02_no_reading_a_late_one_and_no_target_are_three_answers() {
    let today = date(2026, 8, 10);
    let none = facts(Direction::Higher, &[], &[(2026, 3, "100")]);
    let lagging = facts(Direction::Higher, &[(date(2026, 5, 1), "90")], &[(2026, 3, "100")]);
    let abandoned = facts(Direction::Higher, &[(date(2026, 3, 31), "90")], &[(2026, 3, "100")]);
    let unplanned = facts(Direction::Higher, &[(date(2026, 7, 1), "90")], &[(2026, 2, "100")]);

    assert_eq!(none.meta(&at(today)).status, Status::NoData);
    assert_eq!(none.meta(&at(today)).value, None);

    // More than one period behind stays stale, while still carrying forward the last logged reading.
    let stale = abandoned.meta(&at(today));
    assert_eq!(stale.status, Status::Stale);
    assert_eq!(stale.value, Some(90.0));
    assert_eq!(stale.achievement, Some(0.9));

    assert_eq!(unplanned.meta(&at(today)).status, Status::NoTarget);

    // KPIS-B31: one period behind carries forward the last reading and scores it against the target,
    // without reporting a fake 0% period-over-period change.
    let meta = lagging.meta(&at(today));

    assert_eq!(meta.status, Status::NearTarget);
    assert_eq!(meta.value, Some(90.0));
    assert_eq!(meta.achievement, Some(0.9));
    assert_eq!(meta.percent_change, None);
    assert_eq!(meta.current, Some(90.0));
    assert_eq!(meta.current_date, Some(date(2026, 5, 1)));
    assert_eq!(meta.previous, Some(90.0));
}

#[test]
fn kpis_b02_the_effective_target_is_this_period_or_the_first_after_it() {
    let quarterly = Frequency::Quarterly;
    let targets = [
        Target {
            year: 2026,
            period: 2,
            value: dec("1"),
        },
        Target {
            year: 2027,
            period: 1,
            value: dec("3"),
        },
        Target {
            year: 2026,
            period: 4,
            value: dec("2"),
        },
        // KPIS-I02: left by a monthly plan; a quarterly KPI has no period 5.
        Target {
            year: 2026,
            period: 5,
            value: dec("9"),
        },
    ];
    let pick = |year, period| effective_target(&targets, Period { year, period }, quarterly).map(|t| t.value.clone());

    assert_eq!(pick(2026, 2), Some(dec("1")));
    assert_eq!(pick(2026, 3), Some(dec("2")));
    assert_eq!(pick(2027, 1), Some(dec("3")));
    assert_eq!(pick(2027, 2), None);
    // KPIS-I02: an annual KPI has one period, so a quarter's leftover target is never its own.
    let leftover = [Target {
        year: 2026,
        period: 3,
        value: dec("1"),
    }];
    assert_eq!(
        effective_target(&leftover, Period { year: 2026, period: 1 }, Frequency::Annual),
        None
    );
    assert_eq!(
        Period::of(date(2026, 12, 31), Frequency::Monthly),
        Period { year: 2026, period: 12 }
    );
    assert_eq!(
        Period { year: 2026, period: 1 }.shift(-1, quarterly),
        Period { year: 2025, period: 4 }
    );
    assert_eq!(
        Period { year: 2026, period: 1 }.shift(1, Frequency::Annual),
        Period { year: 2027, period: 1 }
    );
}

#[test]
fn kpis_b03_achievement_inverts_with_the_direction_and_is_capped() {
    assert_eq!(
        achievement(Some(&dec("48")), Some(&dec("96")), Direction::Higher),
        Some(0.5)
    );
    assert_eq!(
        achievement(Some(&dec("200")), Some(&dec("100")), Direction::Lower),
        Some(0.5)
    );
    assert_eq!(
        achievement(Some(&dec("5000")), Some(&dec("1")), Direction::Higher),
        Some(9.99)
    );
    assert_eq!(achievement(None, Some(&dec("1")), Direction::Higher), None);
}

#[test]
fn kpis_b04_change_is_measured_against_the_previous_period_not_the_previous_reading() {
    let today = date(2026, 8, 10);
    let busy = facts(
        Direction::Higher,
        &[
            (date(2026, 4, 1), "40"),
            (date(2026, 6, 30), "50"),
            (date(2026, 7, 5), "70"),
            (date(2026, 8, 1), "60"),
            (date(2026, 9, 1), "999"),
        ],
        &[(2026, 3, "100")],
    );
    let meta = busy.meta(&at(today));

    assert_eq!(meta.value, Some(60.0));
    assert_eq!(meta.previous, Some(50.0));
    assert_eq!(meta.percent_change, Some(0.2));
    assert_eq!(percent_change(Some(&dec("5")), Some(&dec("0"))), None);
    assert_eq!(percent_change(Some(&dec("-5")), Some(&dec("-10"))), Some(0.5));
}

#[test]
fn kpis_b26_a_shifted_reading_names_its_own_period_and_never_goes_stale() {
    let today = date(2026, 8, 10);
    let kpi = facts(
        Direction::Higher,
        &[(date(2026, 5, 20), "95")],
        &[(2026, 2, "100"), (2026, 4, "120")],
    );
    let previous = kpi.meta(&MeasuredAt {
        offset: -1,
        ..at(today)
    });
    let next = kpi.meta(&MeasuredAt { offset: 1, ..at(today) });

    assert_eq!(previous.status, Status::NearTarget);
    assert_eq!(previous.value, Some(95.0));
    assert_eq!(previous.effective_target, Some(100.0));
    // KPIS-B31: next period carries forward the last logged reading (95) against its own target (120).
    assert_eq!(next.status, Status::OffTarget);
    assert_eq!(next.value, Some(95.0));
    assert_eq!(next.effective_target, Some(120.0));
    // Today's own reading rolls forward to the next plan and scores the carried-forward reading against it.
    let now = kpi.meta(&at(today));

    assert_eq!(now.effective_target_period, Some(Period { year: 2026, period: 4 }));
    assert_eq!(now.status, Status::OffTarget);
    assert_eq!(now.value, Some(95.0));
}

#[test]
fn kpis_b03_the_record_reads_the_period_either_side_at_its_own_reading() {
    let today = date(2026, 8, 10);
    let kpi = facts(
        Direction::Higher,
        &[(date(2026, 5, 20), "50"), (date(2026, 8, 1), "90")],
        &[(2026, 2, "100"), (2026, 3, "100")],
    );
    let meta = kpi.meta(&at(today));
    let periods = kpi.periods(&at(today), &meta);

    assert_eq!(periods.len(), 3);
    assert_eq!((periods[0].year, periods[0].period), (2026, 2));
    assert_eq!(periods[0].status, Status::OffTarget);
    assert_eq!(periods[0].achievement, Some(0.5));
    assert_eq!(periods[1].status, Status::NearTarget);
    assert_eq!(periods[1].value, Some(90.0));
    // KPIS-B31: Q4 has no reading of its own and no target, so it carries forward Q3's reading as no_target.
    assert_eq!(periods[2].status, Status::NoTarget);
    assert_eq!(periods[2].value, Some(90.0));
    assert_eq!(periods[2].target, None);
}

#[test]
fn kpis_b05_history_carries_forward_readings_into_periods_without_one() {
    let today = date(2026, 12, 20);
    let kpi = facts(
        Direction::Higher,
        &[(date(2026, 2, 10), "100"), (date(2026, 8, 1), "80")],
        &[(2026, 1, "100"), (2026, 2, "100"), (2026, 3, "100"), (2026, 4, "100")],
    );
    let history = kpi.history(&at(today));

    assert_eq!(history.len(), 4);
    assert_eq!(
        (history[0].period, history[0].value, history[0].status),
        (1, Some(100.0), Status::OnTarget)
    );
    assert_eq!(
        (history[1].period, history[1].value, history[1].status),
        (2, Some(100.0), Status::OnTarget)
    );
    assert_eq!(
        (history[2].period, history[2].value, history[2].status),
        (3, Some(80.0), Status::OffTarget)
    );
    assert_eq!(
        (history[3].period, history[3].value, history[3].status),
        (4, Some(80.0), Status::OffTarget)
    );
}

#[test]
fn kpis_b05_history_reaches_back_to_the_first_reading() {
    let kpi = facts(
        Direction::Higher,
        &[(date(2023, 2, 10), "60"), (date(2026, 8, 1), "80")],
        &[(2026, 4, "100")],
    );
    let history = kpi.history(&at(date(2026, 12, 20)));

    assert_eq!(history.len(), 16);
    assert_eq!(
        (history[0].year, history[0].period, history[0].value),
        (2023, 1, Some(60.0))
    );
    assert_eq!(history[15].value, Some(80.0));
}

#[test]
fn kpis_b05_history_is_at_most_the_latest_120_periods() {
    let kpi = facts(Direction::Higher, &[(date(1950, 2, 10), "60")], &[(2026, 4, "100")]);
    let history = kpi.history(&at(date(2026, 12, 20)));

    assert_eq!(history.len(), 120);
    assert_eq!((history[119].year, history[119].period), (2026, 4));
    assert_eq!(history[0].value, Some(60.0));
}

#[test]
fn kpis_b11_the_status_rolls_over_with_the_day() {
    let kpi = facts(Direction::Higher, &[(date(2026, 8, 10), "100")], &[(2026, 3, "100")]);

    assert_eq!(kpi.meta(&at(date(2026, 9, 30))).status, Status::OnTarget);
    // The next quarter has no reading and no target of its own yet.
    assert_ne!(kpi.meta(&at(date(2026, 10, 1))).status, Status::OnTarget);
}

#[test]
fn kpis_i04_the_thresholds_start_at_the_originals_defaults() {
    let Thresholds { higher, lower } = Thresholds::default();

    assert_eq!((higher.on, higher.near), (dec("0.99"), dec("0.85")));
    assert_eq!((lower.on, lower.near), (dec("1.01"), dec("1.18")));
}
