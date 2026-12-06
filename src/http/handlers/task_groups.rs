use laravel::inertia;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;

use super::tasks;
use crate::actions;
use crate::actions::tasks::Grouping;
use crate::models::{TaskPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct GroupTasks {
    #[validate(required, max_length(500))]
    pub title: String,
    #[validate(required, min_items(2), max_items(200))]
    pub ids: Vec<Uuid>,
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<GroupTasks>) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::create, ()).await?;

    match actions::tasks::group(&user, input.title, &input.ids).await? {
        Grouping::Done(parent) => {
            Ok(redirect!(tasks::index).with_query([("view", "all".to_owned()), ("panel", parent.to_string())]))
        }
        Grouping::Refused(titles) => {
            inertia::flash("refused", titles)?;

            invalid!(ids => "rule_violation")
        }
    }
}
