use app::models::{Direction, Frequency};
use app::support::kpis::{
    Facts, MeasuredAt, Period, Point, Status, Target, Thresholds, achievement, effective_target, percent_change, status,
};
use laravel::time::civil::{Date, date};

fn facts(direction: Direction, readings: &[(Date, f64)], targets: &[(i32, i32, f64)]) -> Facts {
    Facts {
        direction,
        frequency: Frequency::Quarterly,
        readings: readings.iter().map(|&(date, value)| Point { date, value }).collect(),
        targets: targets
            .iter()
            .map(|&(year, period, value)| Target { year, period, value })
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

fn read(direction: Direction, current: f64, target: f64) -> Status {
    let today = date(2026, 8, 10);

    status(
        Some(Point {
            date: today,
            value: current,
        }),
        Some(target),
        direction,
        Frequency::Quarterly,
        Thresholds::default(),
        today,
    )
}

#[test]
fn kpis_a01_the_bands_are_read_in_the_direction_the_kpi_moves() {
    assert_eq!(read(Direction::Higher, 99.0, 100.0), Status::OnTarget);
    assert_eq!(read(Direction::Higher, 98.9999, 100.0), Status::NearTarget);
    assert_eq!(read(Direction::Higher, 85.0, 100.0), Status::NearTarget);
    assert_eq!(read(Direction::Higher, 84.0, 100.0), Status::OffTarget);
    assert_eq!(read(Direction::Lower, 101.0, 100.0), Status::OnTarget);
    assert_eq!(read(Direction::Lower, 118.0, 100.0), Status::NearTarget);
    assert_eq!(read(Direction::Lower, 119.0, 100.0), Status::OffTarget);
}

#[test]
fn kpis_a03_a_zero_target_or_differing_signs_have_no_near_band() {
    assert_eq!(read(Direction::Lower, 0.0, 0.0), Status::OnTarget);
    assert_eq!(read(Direction::Lower, 3.0, 0.0), Status::OffTarget);
    assert_eq!(read(Direction::Higher, -5.0, 10.0), Status::OffTarget);
    assert_eq!(read(Direction::Higher, 0.0, 10.0), Status::OffTarget);
    // Both negative: a loss of 12 against a planned loss of 10 is worse, not better.
    assert_eq!(read(Direction::Higher, -12.0, -10.0), Status::OffTarget);
    assert_eq!(read(Direction::Higher, -10.0, -10.0), Status::OnTarget);
    assert_eq!(achievement(Some(3.0), Some(0.0), Direction::Lower), None);
    assert_eq!(achievement(Some(0.0), Some(5.0), Direction::Higher), None);
}

#[test]
fn kpis_a02_no_reading_a_late_one_and_no_target_are_three_answers() {
    let today = date(2026, 8, 10);
    let none = facts(Direction::Higher, &[], &[(2026, 3, 100.0)]);
    let lagging = facts(Direction::Higher, &[(date(2026, 5, 1), 90.0)], &[(2026, 3, 100.0)]);
    let abandoned = facts(Direction::Higher, &[(date(2026, 3, 31), 90.0)], &[(2026, 3, 100.0)]);
    let unplanned = facts(Direction::Higher, &[(date(2026, 7, 1), 90.0)], &[(2026, 2, 100.0)]);

    assert_eq!(none.meta(at(today)).status, Status::NoData);
    assert_eq!(abandoned.meta(at(today)).status, Status::Stale);
    assert_eq!(unplanned.meta(at(today)).status, Status::NoTarget);

    // KPIS-B31: exactly one period behind is lag: no figure, no achievement, but the last reading is kept.
    let meta = lagging.meta(at(today));

    assert_eq!(meta.status, Status::NoData);
    assert_eq!(meta.value, None);
    assert_eq!(meta.achievement, None);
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
            value: 1.0,
        },
        Target {
            year: 2027,
            period: 1,
            value: 3.0,
        },
        Target {
            year: 2026,
            period: 4,
            value: 2.0,
        },
        // KPIS-I02: left by a monthly plan; a quarterly KPI has no period 5.
        Target {
            year: 2026,
            period: 5,
            value: 9.0,
        },
    ];
    let pick = |year, period| effective_target(&targets, Period { year, period }, quarterly).map(|t| t.value);

    assert_eq!(pick(2026, 2), Some(1.0));
    assert_eq!(pick(2026, 3), Some(2.0));
    assert_eq!(pick(2027, 1), Some(3.0));
    assert_eq!(pick(2027, 2), None);
    // KPIS-I02: an annual KPI has one period, so a quarter's leftover target is never its own.
    let leftover = [Target {
        year: 2026,
        period: 3,
        value: 1.0,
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
    assert_eq!(achievement(Some(48.0), Some(96.0), Direction::Higher), Some(0.5));
    assert_eq!(achievement(Some(200.0), Some(100.0), Direction::Lower), Some(0.5));
    assert_eq!(achievement(Some(5000.0), Some(1.0), Direction::Higher), Some(9.99));
    assert_eq!(achievement(None, Some(1.0), Direction::Higher), None);
}

#[test]
fn kpis_b04_change_is_measured_against_the_previous_period_not_the_previous_reading() {
    let today = date(2026, 8, 10);
    let busy = facts(
        Direction::Higher,
        &[
            (date(2026, 4, 1), 40.0),
            (date(2026, 6, 30), 50.0),
            (date(2026, 7, 5), 70.0),
            (date(2026, 8, 1), 60.0),
            (date(2026, 9, 1), 999.0),
        ],
        &[(2026, 3, 100.0)],
    );
    let meta = busy.meta(at(today));

    assert_eq!(meta.value, Some(60.0));
    assert_eq!(meta.previous, Some(50.0));
    assert_eq!(meta.percent_change, Some(0.2));
    assert_eq!(meta.sparkline.len(), 4);
    assert_eq!(percent_change(Some(5.0), Some(0.0)), None);
    assert_eq!(percent_change(Some(-5.0), Some(-10.0)), Some(0.5));
}

#[test]
fn kpis_b26_a_shifted_reading_names_its_own_period_and_never_goes_stale() {
    let today = date(2026, 8, 10);
    let kpi = facts(
        Direction::Higher,
        &[(date(2026, 5, 20), 95.0)],
        &[(2026, 2, 100.0), (2026, 4, 120.0)],
    );
    let previous = kpi.meta(MeasuredAt {
        offset: -1,
        ..at(today)
    });
    let next = kpi.meta(MeasuredAt { offset: 1, ..at(today) });

    assert_eq!(previous.status, Status::NearTarget);
    assert_eq!(previous.value, Some(95.0));
    assert_eq!(previous.effective_target, Some(100.0));
    assert_eq!(next.status, Status::NoData);
    assert_eq!(next.effective_target, Some(120.0));
    // Today's own reading rolls forward to the next plan, and has nothing dated in this period.
    let now = kpi.meta(at(today));

    assert_eq!(now.effective_target_period, Some(Period { year: 2026, period: 4 }));
    assert_eq!(now.status, Status::NoData);
}

#[test]
fn kpis_b03_the_record_reads_the_period_either_side_at_its_own_reading() {
    let today = date(2026, 8, 10);
    let kpi = facts(
        Direction::Higher,
        &[(date(2026, 5, 20), 50.0), (date(2026, 8, 1), 90.0)],
        &[(2026, 2, 100.0), (2026, 3, 100.0)],
    );
    let meta = kpi.meta(at(today));
    let periods = kpi.periods(at(today), &meta);

    assert_eq!(periods.len(), 3);
    assert_eq!((periods[0].year, periods[0].period), (2026, 2));
    assert_eq!(periods[0].status, Status::OffTarget);
    assert_eq!(periods[0].achievement, Some(0.5));
    assert_eq!(periods[1].status, Status::NearTarget);
    assert_eq!(periods[1].value, Some(90.0));
    assert_eq!(periods[2].status, Status::NoData);
    assert_eq!(periods[2].target, None);
}

#[test]
fn kpis_b11_the_status_rolls_over_with_the_day() {
    let kpi = facts(Direction::Higher, &[(date(2026, 8, 10), 100.0)], &[(2026, 3, 100.0)]);

    assert_eq!(kpi.meta(at(date(2026, 9, 30))).status, Status::OnTarget);
    // The next quarter has no reading and no target of its own yet.
    assert_ne!(kpi.meta(at(date(2026, 10, 1))).status, Status::OnTarget);
}

#[test]
fn kpis_i04_the_thresholds_start_at_the_originals_defaults() {
    let Thresholds { higher, lower } = Thresholds::default();

    assert_eq!((higher.on, higher.near), (0.99, 0.85));
    assert_eq!((lower.on, lower.near), (1.01, 1.18));
}
