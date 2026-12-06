use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use crate::actions;
use crate::models::{CommitteePolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct OrderCommittees {
    #[validate(required, min_items(1), max_items(200))]
    pub ids: Vec<Uuid>,
}

pub async fn update(user: Authenticated<User>, Valid(input): Valid<OrderCommittees>) -> laravel::Result<Redirect> {
    user.authorize(CommitteePolicy::update_any, ()).await?;

    if !actions::committees::reorder(&user, &input.ids).await? {
        invalid!(ids => "rule_violation");
    }

    Ok(Redirect::back())
}
