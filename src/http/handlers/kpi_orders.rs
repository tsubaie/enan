use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::kpis::OrderKpis;
use crate::models::{KpiPolicy, User};

/// KPIS-B27.
pub async fn update(user: Authenticated<User>, Valid(input): Valid<OrderKpis>) -> laravel::Result<Redirect> {
    user.authorize(KpiPolicy::reorder, ()).await?;

    if !actions::kpis::reorder(&user, &input.ids).await? {
        invalid!(ids => "conflict");
    }

    Ok(Redirect::back())
}
