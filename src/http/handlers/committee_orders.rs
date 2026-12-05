use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::committees::OrderCommittees;
use crate::models::{CommitteePolicy, User};

pub async fn update(user: Authenticated<User>, Valid(input): Valid<OrderCommittees>) -> laravel::Result<Redirect> {
    user.authorize(CommitteePolicy::update_any, ()).await?;

    if !actions::committees::reorder(&user, &input.ids).await? {
        invalid!(ids => "rule_violation");
    }

    Ok(Redirect::back())
}
