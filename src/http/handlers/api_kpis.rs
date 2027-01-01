use std::collections::HashMap;

use laravel::pagination::Paginator;
use laravel::prelude::*;
use laravel::task;
use laravel::time::civil::Date;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions;
use crate::actions::kpis::{KpiDetail, KpiFilters, KpiRow};
use crate::models::{Kpi, KpiPolicy, User};
use crate::support::json_schema::{Day, Page};
use crate::support::kpis::KpiView;
use crate::support::tasks::today;

#[derive(Serialize, JsonSchema)]
pub struct Kpis {
    #[schemars(with = "Day")]
    today: Date,
    view: KpiView,
    counts: HashMap<KpiView, usize>,
    #[schemars(with = "Page<KpiRow>")]
    kpis: Paginator<KpiRow>,
}

/// MOBILE-B24.
pub async fn index(user: Authenticated<User>, Query(filters): Query<KpiFilters>) -> laravel::Result<Json<Kpis>> {
    user.authorize(KpiPolicy::view_any, ()).await?;

    let query = filters.query(user.viewer_scope().await?);
    let (kpis, counts) = task::try_join!(actions::kpis::list(&query, None), actions::kpis::counts(&query))?;

    Ok(Json(Kpis {
        today: today()?,
        view: query.view,
        counts,
        kpis,
    }))
}

pub async fn show(user: Authenticated<User>, kpi: Kpi) -> laravel::Result<Json<KpiDetail>> {
    Ok(Json(
        actions::kpis::open_record(&user, Some(kpi.id)).await?.or_abort(404)?,
    ))
}
