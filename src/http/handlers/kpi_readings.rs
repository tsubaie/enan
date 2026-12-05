use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::kpis::{EditReading, NewReading, ReadingWrite};
use crate::models::{Kpi, KpiPolicy, KpiReading, User};

pub async fn store(user: Authenticated<User>, kpi: Kpi, Valid(input): Valid<NewReading>) -> laravel::Result<Redirect> {
    user.authorize(KpiPolicy::update, &kpi).await?;

    answer(actions::kpis::add_reading(&user, &kpi, input).await?)
}

pub async fn update(
    user: Authenticated<User>,
    Params((kpi, reading)): Params<(Uuid, Uuid)>,
    Valid(input): Valid<EditReading>,
) -> laravel::Result<Redirect> {
    let (kpi, reading) = held(&user, kpi, reading).await?;

    answer(actions::kpis::edit_reading(&user, &kpi, &reading, input).await?)
}

pub async fn destroy(
    user: Authenticated<User>,
    Params((kpi, reading)): Params<(Uuid, Uuid)>,
) -> laravel::Result<Redirect> {
    let (kpi, reading) = held(&user, kpi, reading).await?;

    actions::kpis::remove_reading(&user, &kpi, &reading).await?;

    Ok(Redirect::back())
}

/// The KPI and its reading: a reading is only ever reached through the KPI it belongs to.
async fn held(user: &User, kpi: Uuid, reading: Uuid) -> laravel::Result<(Kpi, KpiReading)> {
    let kpi = Kpi::find_or_fail(kpi).await?;
    user.authorize(KpiPolicy::update, &kpi).await?;

    let reading = KpiReading::query()
        .filter(KpiReading::id.eq(reading) & KpiReading::kpi_id.eq(kpi.id))
        .first_or_fail()
        .await?;

    Ok((kpi, reading))
}

fn answer(write: ReadingWrite) -> laravel::Result<Redirect> {
    match write {
        ReadingWrite::Done => Ok(Redirect::back()),
        ReadingWrite::Duplicate => invalid!(reading_date => "duplicate"),
        ReadingWrite::Stale => invalid!(revision => "conflict"),
    }
}
