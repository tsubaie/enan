use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::Sometimes;
use serde::Deserialize;

use crate::actions;
use crate::actions::kpis::{NewReading, ReadingWrite};
use crate::models::{Kpi, KpiPolicy, KpiReading, User};

#[derive(Deserialize)]
pub struct ReadingParams {
    reading: Uuid,
}

#[laravel::input]
#[validate(authorize(KpiPolicy::view, route))]
pub struct EditReading {
    #[validate(required)]
    pub revision: i64,
    #[validate(max_length(2000))]
    pub note: Sometimes<Option<String>>,
}

pub async fn store(user: Authenticated<User>, kpi: Kpi, Valid(input): Valid<NewReading>) -> laravel::Result<Redirect> {
    actions::kpis::record_reading(&user, &kpi, input).await?;

    Ok(Redirect::back())
}

pub async fn update(
    user: Authenticated<User>,
    kpi: Kpi,
    Params(params): Params<ReadingParams>,
    Valid(input): Valid<EditReading>,
) -> laravel::Result<Redirect> {
    let reading = held(&user, &kpi, params.reading).await?;

    answer(actions::kpis::edit_reading(&user, &kpi, &reading, input.revision, input.note.present().cloned()).await?)
}

pub async fn destroy(
    user: Authenticated<User>,
    kpi: Kpi,
    Params(params): Params<ReadingParams>,
) -> laravel::Result<Redirect> {
    let reading = held(&user, &kpi, params.reading).await?;

    actions::kpis::remove_reading(&user, &kpi, &reading).await?;

    Ok(Redirect::back())
}

/// The KPI's reading: a reading is only ever reached through the KPI it belongs to.
async fn held(user: &User, kpi: &Kpi, reading: Uuid) -> laravel::Result<KpiReading> {
    user.authorize(KpiPolicy::record_reading, kpi).await?;

    KpiReading::query()
        .filter(KpiReading::id.eq(reading) & KpiReading::kpi_id.eq(kpi.id))
        .first_or_fail()
        .await
}

fn answer(write: ReadingWrite) -> laravel::Result<Redirect> {
    actions::kpis::settle_reading(write)?;

    Ok(Redirect::back())
}
