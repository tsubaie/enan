use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use super::tasks;
use crate::models::{TaskPolicy, User};
use crate::services::tasks::{GroupTasks, Grouping, TaskService};

/// TASKS-B09: the bulk bar's "Group under a new parent".
pub async fn store(
    user: Authenticated<User>,
    service: Inject<dyn TaskService>,
    Valid(input): Valid<GroupTasks>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::create, ()).await?;

    match service.group(&user, input).await? {
        // The new parent is in the inbox, so the list behind its record shows every open task...
        Grouping::Done(parent) => {
            Ok(redirect!(tasks::index).with_query([("view", "all".to_owned()), ("panel", parent.to_string())]))
        }
        // The page names the tasks that stopped it; their titles ride beside the refusal...
        Grouping::Refused(titles) => {
            inertia::flash("refused", titles)?;

            invalid!(ids => "rule_violation")
        }
    }
}
