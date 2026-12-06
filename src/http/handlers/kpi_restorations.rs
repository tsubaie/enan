use laravel::prelude::*;

use super::kpis::DeleteKpi;
use super::people::saved;
use crate::actions;
use crate::models::{Kpi, KpiPolicy, User};

pub async fn store(user: Authenticated<User>, kpi: Kpi, Valid(input): Valid<DeleteKpi>) -> laravel::Result<Redirect> {
    user.authorize(KpiPolicy::restore, &kpi).await?;

    saved(actions::kpis::restore(&user, &kpi, input.revision, input.op).await?)
}
