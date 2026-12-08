use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde::Deserialize;

use crate::actions;
use crate::models::{Committee, CommitteeDecision, CommitteePolicy, CommitteeStatus, TaskPolicy, User};

#[derive(Deserialize)]
pub struct DecisionParams {
    decision: Uuid,
}

#[laravel::input]
#[validate(authorize(CommitteePolicy::view, route("committee")))]
pub struct NewDecisionTask {
    #[validate(required, max_length(500))]
    pub title: String,
}

pub async fn store(
    user: Authenticated<User>,
    committee: Committee,
    Params(params): Params<DecisionParams>,
    Valid(input): Valid<NewDecisionTask>,
) -> laravel::Result<Redirect> {
    user.authorize(TaskPolicy::create, ()).await?;

    if committee.deleted_at.is_some() || committee.status != CommitteeStatus::Active {
        invalid!(title => "rule_violation");
    }

    let decision = CommitteeDecision::query()
        .filter(
            CommitteeDecision::id.eq(params.decision)
                & CommitteeDecision::committee_id.eq(committee.id)
                & CommitteeDecision::live(),
        )
        .first_or_fail()
        .await?;

    actions::committees::add_decision_task(&user, &committee, &decision, input.title).await?;

    Ok(Redirect::back())
}
