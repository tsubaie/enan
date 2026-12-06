use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::tasks::NewTask;
use crate::models::{Committee, CommitteePolicy, CommitteeStatus, TaskPolicy, TaskStatus, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewCommitteeTask {
    #[validate(required, max_length(500))]
    pub title: String,
}

/// COMM-B03: adds a task straight into an active committee from its detail panel.
pub async fn store(
    user: Authenticated<User>,
    committee: Committee,
    Valid(input): Valid<NewCommitteeTask>,
) -> laravel::Result<Redirect> {
    user.authorize(CommitteePolicy::view, &committee).await?;
    user.authorize(TaskPolicy::create, ()).await?;

    if committee.deleted_at.is_some() || committee.status != CommitteeStatus::Active {
        invalid!(title => "rule_violation");
    }

    actions::tasks::create(
        &user,
        NewTask {
            title: input.title,
            description: None,
            status: TaskStatus::default(),
            priority: None,
            due_date: None,
            parent_id: None,
            owner_id: None,
            committee_id: Some(committee.id),
            source_note_id: None,
        },
    )
    .await?;

    Ok(Redirect::back())
}
