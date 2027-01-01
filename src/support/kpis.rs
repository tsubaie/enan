use laravel::numeric::Decimal;
use laravel::prelude::Enum;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::models::{Direction, Frequency};
use crate::support::json_schema::Day;
use crate::support::search::normalize;

/// KPIS-B05: ten years of months; the chart's `TREND_PERIODS` is the same.
const HISTORY_PERIODS: i32 = 120;

/// KPIS-B01: "off target" and "no data" are different answers, so they are different statuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "KpiStatus")]
pub enum Status {
    OnTarget,
    NearTarget,
    OffTarget,
    NoData,
    Stale,
    NoTarget,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KpiView {
    #[default]
    All,
    Attention,
    OnTarget,
    NearTarget,
    OffTarget,
    NoData,
    Stale,
    NoTarget,
    Trash,
}

/// The orders a reader can choose; with none chosen the scorecard is in the workspace's own order (KPIS-B27).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KpiSort {
    Attention,
    Status,
    Name,
    Change,
}

/// KPIS-B26: the period the whole page is read against, when it is not the effective one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Enum, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "KpiCompare")]
pub enum Compare {
    Previous,
    Next,
}

impl Compare {
    pub fn offset(compare: Option<Self>) -> i32 {
        match compare {
            Some(Self::Previous) => -1,
            Some(Self::Next) => 1,
            None => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Band {
    pub on: Decimal,
    pub near: Decimal,
}

/// KPIS-I04: when a ratio of reading to target counts as on target, and as near it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct Thresholds {
    pub higher: Band,
    pub lower: Band,
}

fn dec(text: &str) -> Decimal {
    text.parse().expect("valid decimal constant")
}

fn to_f64(value: &Decimal) -> f64 {
    value.to_f64().unwrap_or_default()
}

impl Default for Thresholds {
    fn default() -> Self {
        Self {
            higher: Band {
                on: dec("0.99"),
                near: dec("0.85"),
            },
            lower: Band {
                on: dec("1.01"),
                near: dec("1.18"),
            },
        }
    }
}

/// One reporting period of a KPI's cadence: 1 to 12 monthly, 1 to 4 quarterly, 1 annually.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(rename = "KpiPeriod")]
pub struct Period {
    pub year: i32,
    pub period: i32,
}

impl Period {
    pub fn of(day: Date, frequency: Frequency) -> Self {
        let months = 12 / frequency.periods_per_year();

        Self {
            year: i32::from(day.year()),
            period: (i32::from(day.month()) - 1) / months + 1,
        }
    }

    /// ASST-W08: a period written in the cadence's own form: `2027-03`, `2027-Q1` or `2027`. A period written in
    /// another cadence's form is no period of this KPI, so a month is never read as a quarter.
    pub fn parse(text: &str, frequency: Frequency) -> Option<Self> {
        let (year, period) = match (frequency, text.trim().split_once('-')) {
            (Frequency::Annual, None) => (text.trim(), "1"),
            (Frequency::Quarterly, Some((year, quarter))) => (year, quarter.strip_prefix(['Q', 'q'])?),
            (Frequency::Monthly, Some((year, month))) if month.len() == 2 => (year, month),
            _ => return None,
        };
        let year = year.parse().ok().filter(|year| (1900..=2999).contains(year))?;
        let period = period
            .parse()
            .ok()
            .filter(|period| (1..=frequency.periods_per_year()).contains(period))?;

        Some(Self { year, period })
    }

    /// The form `parse` reads.
    pub fn code(self, frequency: Frequency) -> String {
        match frequency {
            Frequency::Monthly => format!("{}-{:02}", self.year, self.period),
            Frequency::Quarterly => format!("{}-Q{}", self.year, self.period),
            Frequency::Annual => self.year.to_string(),
        }
    }

    /// One comparable number, so "this period or the first after it" is an ordering.
    pub fn index(self, frequency: Frequency) -> i32 {
        self.year * frequency.periods_per_year() + self.period - 1
    }

    pub fn shift(self, by: i32, frequency: Frequency) -> Self {
        let size = frequency.periods_per_year();
        let index = self.index(frequency) + by;

        Self {
            year: index.div_euclid(size),
            period: index.rem_euclid(size) + 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Point {
    pub date: Date,
    pub value: Decimal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub year: i32,
    pub period: i32,
    pub value: Decimal,
}

impl Target {
    fn at(&self) -> Period {
        Period {
            year: self.year,
            period: self.period,
        }
    }
}

/// What a KPI's answers are worked out from. Statuses are never stored: every read works them out again.
#[derive(Clone, Debug)]
pub struct Facts {
    pub direction: Direction,
    pub frequency: Frequency,
    pub readings: Vec<Point>,
    pub targets: Vec<Target>,
}

/// When and how a scorecard is read: the workspace's day, its thresholds, and the compared period (KPIS-B26).
#[derive(Clone, Debug)]
pub struct MeasuredAt {
    pub today: Date,
    pub thresholds: Thresholds,
    pub offset: i32,
}

#[derive(Clone, Debug, Serialize, JsonSchema)]
#[schemars(rename = "KpiMeta")]
pub struct Meta {
    /// The last reading taken, whichever period it falls in.
    pub current: Option<f64>,
    #[schemars(with = "Option<Day>")]
    pub current_date: Option<Date>,
    /// KPIS-B31: the period's figure, falling back to the last reading on or before it.
    pub value: Option<f64>,
    /// The period before today's; the change is measured against it.
    #[serde(skip)]
    pub previous: Option<f64>,
    pub percent_change: Option<f64>,
    pub effective_target: Option<f64>,
    pub effective_target_period: Option<Period>,
    pub status: Status,
    pub achievement: Option<f64>,
}

/// KPIS-B03: one period as the record's toggle reads it.
#[derive(Clone, Debug, Serialize, JsonSchema)]
#[schemars(rename = "KpiPeriodView")]
pub struct PeriodView {
    pub year: i32,
    pub period: i32,
    pub value: Option<f64>,
    pub target: Option<f64>,
    pub achievement: Option<f64>,
    pub status: Status,
}

/// KPIS-B01.
pub fn status(
    current: Option<&Point>,
    target: Option<&Decimal>,
    direction: Direction,
    frequency: Frequency,
    thresholds: &Thresholds,
    today: Date,
) -> Status {
    let Some(current) = current else {
        return Status::NoData;
    };
    let behind = Period::of(today, frequency).index(frequency) - Period::of(current.date, frequency).index(frequency);

    // One missed period carries forward the last reading; more than one is nobody maintaining the measure.
    if behind > 1 {
        return Status::Stale;
    }

    let Some(target) = target else {
        return Status::NoTarget;
    };
    let value = &current.value;
    let zero = Decimal::from(0);
    let higher = direction == Direction::Higher;

    // No "near" band without a ratio of same-signed values...
    if target.is_zero() || value.is_zero() || (value < &zero) != (target < &zero) {
        let met = if higher { value >= target } else { value <= target };

        return if met { Status::OnTarget } else { Status::OffTarget };
    }

    // Exact decimal comparison via cross-multiplication (avoids repeating-decimal rounding).
    // Both negative flips the inequality when multiplying by the negative denominator.
    let band = if higher { &thresholds.higher } else { &thresholds.lower };
    let within = |limit: &Decimal| {
        if target < &zero {
            let bound = limit * value;

            if higher { target <= &bound } else { target >= &bound }
        } else {
            let bound = limit * target;

            if higher { value >= &bound } else { value <= &bound }
        }
    };

    if within(&band.on) {
        Status::OnTarget
    } else if within(&band.near) {
        Status::NearTarget
    } else {
        Status::OffTarget
    }
}

/// KPIS-B03: 100 percent means on target in both directions; capped at 999 percent.
pub fn achievement(current: Option<&Decimal>, target: Option<&Decimal>, direction: Direction) -> Option<f64> {
    let (current, target) = (current?, target?);
    let zero = Decimal::from(0);

    if target <= &zero || current <= &zero {
        return None;
    }

    let ratio = match direction {
        Direction::Higher => current / target,
        Direction::Lower => target / current,
    };

    Some(to_f64(&ratio.min(dec("9.99"))))
}

/// KPIS-B04.
pub fn percent_change(current: Option<&Decimal>, previous: Option<&Decimal>) -> Option<f64> {
    let (current, previous) = (current?, previous?);

    (!previous.is_zero()).then(|| to_f64(&((current - previous) / previous.abs())))
}

/// KPIS-B02: the current period's target, else the earliest future one, else none.
pub fn effective_target(targets: &[Target], period: Period, frequency: Frequency) -> Option<&Target> {
    let now = period.index(frequency);

    targets
        .iter()
        // KPIS-I02: a period the cadence does not have would index as another period's.
        .filter(|target| target.period <= frequency.periods_per_year() && target.at().index(frequency) >= now)
        .min_by_key(|target| target.at().index(frequency))
}

impl Facts {
    /// The last reading taken up to today.
    pub fn current(&self, today: Date) -> Option<&Point> {
        self.readings
            .iter()
            .filter(|point| point.date <= today)
            .max_by_key(|point| point.date)
    }

    /// The last reading dated inside `period` up to `today`, for period-over-period change.
    pub fn value_in(&self, period: Period, today: Date) -> Option<&Decimal> {
        self.readings
            .iter()
            .filter(|point| point.date <= today && Period::of(point.date, self.frequency) == period)
            .max_by_key(|point| point.date)
            .map(|point| &point.value)
    }

    /// KPIS-B31: a period's figure is the last reading dated inside it, or the last reading taken before it.
    pub fn latest_by(&self, period: Period, today: Date) -> Option<&Decimal> {
        let limit = period.index(self.frequency);

        self.readings
            .iter()
            .filter(|point| {
                point.date <= today && Period::of(point.date, self.frequency).index(self.frequency) <= limit
            })
            .max_by_key(|point| point.date)
            .map(|point| &point.value)
    }

    fn target_in(&self, period: Period) -> Option<&Decimal> {
        self.targets
            .iter()
            .find(|target| target.at() == period)
            .map(|target| &target.value)
    }

    /// A period other than the effective one: read at its last logged reading up to that period, against its own target, without freshness.
    fn neighbour(
        &self,
        at: &MeasuredAt,
        period: Period,
        target: Option<&Decimal>,
    ) -> (Option<f64>, Option<f64>, Status) {
        let Some(value) = self.latest_by(period, at.today) else {
            return (None, None, Status::NoData);
        };
        let read_today = Point {
            date: at.today,
            value: value.clone(),
        };

        (
            Some(to_f64(value)),
            achievement(Some(value), target, self.direction),
            status(
                Some(&read_today),
                target,
                self.direction,
                self.frequency,
                &at.thresholds,
                at.today,
            ),
        )
    }

    /// The lists load only the readings since 1 January last year, plus each KPI's latest
    /// (`actions::kpis::status_readings`): widen that window before this reads further back.
    pub fn meta(&self, at: &MeasuredAt) -> Meta {
        let current = self.current(at.today);
        let now = Period::of(at.today, self.frequency);
        let period = now.shift(at.offset, self.frequency);
        // KPIS-B26: a shifted reading names its own period's target exactly; the effective one rolls forward.
        let target = if at.offset == 0 {
            effective_target(&self.targets, period, self.frequency)
        } else {
            self.targets.iter().find(|target| target.at() == period)
        };
        let goal = target.map(|target| &target.value);
        let previous = self.value_in(now.shift(-1, self.frequency), at.today);

        let (value, achieved, status) = if at.offset == 0 {
            let status = status(current, goal, self.direction, self.frequency, &at.thresholds, at.today);
            // KPIS-B31: always show the last logged reading (even when stale); only empty KPIs have no figure.
            let value_dec = current.map(|point| &point.value);

            (
                value_dec.map(to_f64),
                achievement(value_dec, goal, self.direction),
                status,
            )
        } else {
            self.neighbour(at, period, goal)
        };

        Meta {
            current: current.map(|point| to_f64(&point.value)),
            current_date: current.map(|point| point.date),
            value,
            previous: previous.map(to_f64),
            // KPIS-B04: a period with no reading of its own has no new movement to report (avoiding
            // a false 0% when carrying forward). Under a compared period the move stays the latest
            // reading's against last period, as in the original.
            percent_change: percent_change(
                if at.offset == 0 {
                    self.value_in(now, at.today)
                } else {
                    current.map(|point| &point.value)
                },
                previous,
            ),
            effective_target: goal.map(to_f64),
            effective_target_period: target.map(Target::at),
            status,
            achievement: achieved,
        }
    }

    /// KPIS-B03: the effective period with the one either side. The middle one repeats the row's own answer.
    pub fn periods(&self, at: &MeasuredAt, meta: &Meta) -> Vec<PeriodView> {
        let base = meta
            .effective_target_period
            .unwrap_or_else(|| Period::of(at.today, self.frequency));

        [-1, 0, 1]
            .into_iter()
            .map(|offset| {
                let slot = base.shift(offset, self.frequency);
                let target = self.target_in(slot);
                let (value, achievement, status) = if offset == 0 {
                    (meta.value, meta.achievement, meta.status)
                } else {
                    self.neighbour(at, slot, target)
                };

                PeriodView {
                    year: slot.year,
                    period: slot.period,
                    value,
                    target: target.map(to_f64),
                    achievement,
                    status,
                }
            })
            .collect()
    }

    /// KPIS-B05: every period from the earliest reading through the trend's end, at most the latest `HISTORY_PERIODS`,
    /// carrying forward the last logged reading into periods without one, each against its own target.
    pub fn history(&self, at: &MeasuredAt) -> Vec<PeriodView> {
        let reading_periods: Vec<Period> = self
            .readings
            .iter()
            .filter(|point| point.date <= at.today)
            .map(|point| Period::of(point.date, self.frequency))
            .collect();

        let Some(first) = reading_periods
            .iter()
            .copied()
            .min_by_key(|slot| slot.index(self.frequency))
        else {
            return Vec::new();
        };

        let now = Period::of(at.today, self.frequency);
        let year_end = Period {
            year: now.year,
            period: self.frequency.periods_per_year(),
        };
        let last_mark = reading_periods
            .iter()
            .copied()
            .chain(
                self.targets
                    .iter()
                    .filter(|target| target.period <= self.frequency.periods_per_year())
                    .map(Target::at),
            )
            .map(|slot| slot.index(self.frequency))
            .max()
            .unwrap_or_else(|| now.index(self.frequency));

        let last_idx = last_mark
            .max(now.index(self.frequency))
            .min(year_end.index(self.frequency));
        let first_idx = first.index(self.frequency).max(last_idx - HISTORY_PERIODS + 1);
        let now_idx = now.index(self.frequency);

        (first_idx..=last_idx)
            .map(|index| {
                let slot = now.shift(index - now_idx, self.frequency);
                let target = self.target_in(slot);
                let (value, achievement, status) = self.neighbour(at, slot, target);

                PeriodView {
                    year: slot.year,
                    period: slot.period,
                    value,
                    target: target.map(to_f64),
                    achievement,
                    status,
                }
            })
            .collect()
    }
}

/// KPIS-B07: what needs attention first. "No target" outranks "on target": unanswered is not healthy.
pub fn severity(status: Status) -> i64 {
    match status {
        Status::OffTarget => 0,
        Status::Stale => 1,
        Status::NoData => 2,
        Status::NearTarget => 3,
        Status::NoTarget => 4,
        Status::OnTarget => 5,
    }
}

pub fn needs_attention(status: Status) -> bool {
    matches!(status, Status::OffTarget | Status::Stale | Status::NoData)
}

/// The name first, then the category and the notes (KPIS-B07 search).
pub fn search_text(name: &str, category: Option<&str>, notes: Option<&str>) -> String {
    let rest: Vec<String> = [category, notes].into_iter().flatten().map(normalize).collect();

    format!("{}\n{}", normalize(name.trim()), rest.join(" "))
}
