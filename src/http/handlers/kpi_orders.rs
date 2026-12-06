use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::actions;
use crate::models::{KpiPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct OrderKpis {
    /// KPIS-B27: the measures that changed places, in their new order.
    #[validate(required, min_items(1), max_items(200), distinct)]
    pub ids: Vec<Uuid>,
}

/// KPIS-B27.
pub async fn update(user: Authenticated<User>, Valid(input): Valid<OrderKpis>) -> laravel::Result<Redirect> {
    user.authorize(KpiPolicy::reorder, ()).await?;

    if !actions::kpis::reorder(&user, &input.ids).await? {
        invalid!(ids => "conflict");
    }

    Ok(Redirect::back())
}
