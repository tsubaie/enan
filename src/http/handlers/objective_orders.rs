use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::actions;
use crate::models::{ObjectivePolicy, User};

#[laravel::input]
#[validate(authorize(ObjectivePolicy::manage))]
pub struct OrderObjectives {
    #[validate(required, min_items(1), max_items(200), distinct)]
    pub ids: Vec<Uuid>,
}

pub async fn update(user: Authenticated<User>, Valid(input): Valid<OrderObjectives>) -> laravel::Result<Redirect> {
    if !actions::objectives::reorder(&user, &input.ids).await? {
        invalid!(ids => "conflict");
    }

    Ok(Redirect::back())
}
