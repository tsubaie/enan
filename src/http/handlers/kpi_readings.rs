use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::civil::Date;
use laravel::validation::{Sometimes, invalid};
use serde::Deserialize;

use crate::actions;
use crate::actions::kpis::ReadingWrite;
use crate::models::{Kpi, KpiPolicy, KpiReading, User};

#[derive(Deserialize)]
pub struct ReadingParams {
    reading: Uuid,
}

#[laravel::input]
#[validate(authorize(KpiPolicy::view, route))]
pub struct NewReading {
    #[validate(required)]
    pub reading_date: Date,
    #[validate(required, min_value(-9999999999_i64), max_value(9999999999_i64))]
    pub value: Decimal,
    #[validate(max_length(2000))]
    pub note: Option<String>,
    /// KPIS-B09: the reader has seen that the date has a reading and wants this one in its place.
    #[serde(default)]
    pub overwrite: bool,
}

#[laravel::input]
#[validate(authorize(KpiPolicy::view, route))]
pub struct EditReading {
    #[validate(required)]
    pub revision: i64,
    #[validate(max_length(2000))]
    pub note: Sometimes<Option<String>>,
}

/// What the page and the connector (MCP-B18) both do with a new reading.
pub async fn add(user: &User, kpi: &Kpi, input: NewReading) -> laravel::Result<()> {
    user.authorize(KpiPolicy::record_reading, kpi).await?;

    settle(actions::kpis::add_reading(user, kpi, input.reading_date, input.value, input.note, input.overwrite).await?)
}

pub async fn store(user: Authenticated<User>, kpi: Kpi, Valid(input): Valid<NewReading>) -> laravel::Result<Redirect> {
    add(&user, &kpi, input).await?;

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
    settle(write)?;

    Ok(Redirect::back())
}

fn settle(write: ReadingWrite) -> laravel::Result<()> {
    match write {
        ReadingWrite::Done => Ok(()),
        ReadingWrite::Duplicate => invalid!(reading_date => "duplicate"),
        ReadingWrite::Stale => invalid!(revision => "conflict"),
    }
}
