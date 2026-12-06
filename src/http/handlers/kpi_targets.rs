use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::kpis::{SetTargets, TargetsWrite};
use crate::models::{Kpi, KpiPolicy, User};

/// KPIS-B08.
pub async fn update(user: Authenticated<User>, kpi: Kpi, Valid(input): Valid<SetTargets>) -> laravel::Result<Redirect> {
    user.authorize(KpiPolicy::update, &kpi).await?;

    match actions::kpis::set_targets(&user, &kpi, input).await? {
        TargetsWrite::Done => Ok(Redirect::back()),
        TargetsWrite::OutsideCadence => invalid!(items => "period_outside_cadence"),
        TargetsWrite::Repeated => invalid!(items => "distinct"),
    }
}
