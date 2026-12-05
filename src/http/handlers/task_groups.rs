use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use super::tasks;
use crate::actions;
use crate::actions::tasks::{GroupTasks, Grouping};
use crate::models::{TaskPolicy, User};

pub async fn store(user: Authenticated<User>, Valid(input): Valid<GroupTasks>) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::create, ()).await?;

    match actions::tasks::group(&user, input).await? {
        Grouping::Done(parent) => {
            Ok(redirect!(tasks::index).with_query([("view", "all".to_owned()), ("panel", parent.to_string())]))
        }
        Grouping::Refused(titles) => {
            inertia::flash("refused", titles)?;

            invalid!(ids => "rule_violation")
        }
    }
}
