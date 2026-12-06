use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::objectives::OrderObjectives;
use crate::models::User;

pub async fn update(user: Authenticated<User>, Valid(input): Valid<OrderObjectives>) -> laravel::Result<Redirect> {
    if !actions::objectives::reorder(&user, &input.ids).await? {
        invalid!(ids => "conflict");
    }

    Ok(Redirect::back())
}
