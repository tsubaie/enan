use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::kpis::{TargetChange, TargetsWrite};
use crate::models::{Kpi, KpiPolicy, User};

#[laravel::input]
#[validate(authorize(KpiPolicy::view, route("kpi")))]
pub struct SetTargets {
    #[validate(required, min_items(1), max_items(40))]
    pub items: Vec<PeriodTarget>,
}

#[laravel::input]
pub struct PeriodTarget {
    #[validate(required, min_value(1900), max_value(2999))]
    pub year: i32,
    #[validate(required, min_value(1), max_value(12))]
    pub period: i32,
    /// Empty takes the period's target back.
    #[validate(min_value(-9999999999_i64), max_value(9999999999_i64))]
    pub target_value: Option<Decimal>,
}

/// KPIS-B08.
pub async fn update(user: Authenticated<User>, kpi: Kpi, Valid(input): Valid<SetTargets>) -> laravel::Result<Redirect> {
    user.authorize(KpiPolicy::set_targets, &kpi).await?;

    let items = input
        .items
        .into_iter()
        .map(|item| TargetChange {
            year: item.year,
            period: item.period,
            target_value: item.target_value,
        })
        .collect();

    match actions::kpis::set_targets(&user, &kpi, items).await? {
        TargetsWrite::Done => Ok(Redirect::back()),
        TargetsWrite::OutsideCadence => invalid!(items => "period_outside_cadence"),
        TargetsWrite::Repeated => invalid!(items => "distinct"),
    }
}
