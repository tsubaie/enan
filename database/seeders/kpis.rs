use laravel::db::seeder;
use laravel::model::create;
use laravel::numeric::Decimal;
use laravel::time::ToSpan;

use crate::models::{Direction, Frequency, Kpi, KpiReading, KpiTarget, Objective, Person, Unit};
use crate::support::kpis::{Period, search_text};
use crate::support::tasks::today;

/// One KPI of the demonstration scorecard. `readings` run from the oldest period to the current one.
struct Sample {
    name: &'static str,
    unit: Unit,
    direction: Direction,
    frequency: Frequency,
    category: &'static str,
    /// Which of the three objectives it serves; none files it under "No objective".
    objective: Option<usize>,
    target: Option<&'static str>,
    readings: &'static [&'static str],
    /// How many periods back the newest reading is: more than one makes the KPI stale.
    behind: i32,
}

const SAMPLES: &[Sample] = &[
    Sample {
        name: "الإيرادات",
        unit: Unit::Sar,
        direction: Direction::Higher,
        frequency: Frequency::Quarterly,
        category: "مالي",
        objective: Some(0),
        target: Some("5000000"),
        readings: &["4200000", "4400000", "4900000", "5350000"],
        behind: 0,
    },
    Sample {
        name: "هامش الربح التشغيلي",
        unit: Unit::Percent,
        direction: Direction::Higher,
        frequency: Frequency::Quarterly,
        category: "مالي",
        objective: Some(0),
        target: Some("18"),
        readings: &["16.5", "17", "17.2", "16.8"],
        behind: 0,
    },
    Sample {
        name: "تكلفة اكتساب العميل",
        unit: Unit::Sar,
        direction: Direction::Lower,
        frequency: Frequency::Quarterly,
        category: "مالي",
        objective: Some(0),
        target: Some("900"),
        readings: &["1150", "1100", "1080", "1120"],
        behind: 0,
    },
    Sample {
        name: "رضا العملاء",
        unit: Unit::Points,
        direction: Direction::Higher,
        frequency: Frequency::Quarterly,
        category: "العملاء",
        objective: Some(1),
        target: Some("4.5"),
        readings: &["4.2", "4.3", "4.4", "4.6"],
        behind: 0,
    },
    Sample {
        name: "صافي نقاط الترويج",
        unit: Unit::Count,
        direction: Direction::Higher,
        frequency: Frequency::Quarterly,
        category: "العملاء",
        objective: Some(1),
        target: Some("50"),
        readings: &["38", "41", "43", "44"],
        behind: 0,
    },
    Sample {
        name: "متوسط أيام إنجاز المعاملة",
        unit: Unit::Count,
        direction: Direction::Lower,
        frequency: Frequency::Monthly,
        category: "التشغيل",
        objective: Some(2),
        target: Some("5"),
        readings: &["6.5", "6.1", "5.8", "5.4", "5.1", "4.9"],
        behind: 0,
    },
    Sample {
        name: "الالتزام بمواعيد التسليم",
        unit: Unit::Percent,
        direction: Direction::Higher,
        frequency: Frequency::Monthly,
        category: "التشغيل",
        objective: Some(2),
        target: None,
        readings: &["91", "92", "90", "93", "94", "96"],
        behind: 0,
    },
    Sample {
        name: "معدل دوران الموظفين",
        unit: Unit::Percent,
        direction: Direction::Lower,
        frequency: Frequency::Annual,
        category: "الموارد البشرية",
        objective: None,
        target: Some("8"),
        readings: &["9.5"],
        behind: 2,
    },
];

/// A scorecard to look at: three objectives and eight KPIs in every status, with a year of
/// readings and targets counted back from today. Run it with `db:seed kpis`; a database that
/// already has a KPI is left as it is.
#[seeder(without_events)]
pub async fn kpis() -> laravel::Result<()> {
    if Kpi::query().exists().await? {
        return Ok(());
    }

    let today = today()?;
    let owner = Person::first_where(Person::assignable()).await?.map(|person| person.id);
    let mut objectives = Vec::new();

    for (order, name) in (0_i64..).zip(["النمو المالي", "رضا المستفيدين", "الكفاءة التشغيلية"])
    {
        objectives.push(
            create!(Objective {
                name: name,
                sort_order: order
            })
            .await?,
        );
    }

    for (order, sample) in (0_i64..).zip(SAMPLES) {
        let kpi = create!(Kpi {
            name: sample.name,
            unit: sample.unit,
            direction: sample.direction,
            frequency: sample.frequency,
            category: sample.category,
            objective_id: sample.objective.map(|index| objectives[index].id),
            owner_id: owner,
            sort_order: order,
            reminders_enabled: owner.is_some(),
            search_text: search_text(sample.name, Some(sample.category), None),
        })
        .await?;
        let months = 12 / sample.frequency.periods_per_year();
        let periods_back = |back: i32| today.saturating_sub((back * months).months());

        for (back, value) in (sample.behind..).zip(sample.readings.iter().rev()) {
            create!(KpiReading {
                kpi_id: kpi.id,
                reading_date: periods_back(back),
                value: value.parse::<Decimal>()?,
            })
            .await?;
        }

        // A target for each period that has a reading, and for the current one.
        let Some(target) = sample.target else { continue };
        let reach = sample.behind + i32::try_from(sample.readings.len()).unwrap_or(0);

        for back in 0..reach {
            let period = Period::of(periods_back(back), sample.frequency);

            create!(KpiTarget {
                kpi_id: kpi.id,
                year: period.year,
                period: period.period,
                target_value: target.parse::<Decimal>()?,
            })
            .await?;
        }
    }

    Ok(())
}
