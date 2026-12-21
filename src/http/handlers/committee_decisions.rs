use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde::Deserialize;

use crate::actions;
use crate::actions::committees::{DecisionWrite, EditCommitteeDecision, NewCommitteeDecision};
use crate::models::{Committee, CommitteeDecision, CommitteePolicy, User};

#[derive(Deserialize)]
pub struct DecisionParams {
    decision: Uuid,
}

pub async fn store(
    user: Authenticated<User>,
    committee: Committee,
    Valid(input): Valid<NewCommitteeDecision>,
) -> laravel::Result<Redirect> {
    user.authorize(CommitteePolicy::update, &committee).await?;

    answer(actions::committees::add_decision(&user, &committee, input).await?)
}

pub async fn update(
    user: Authenticated<User>,
    committee: Committee,
    Params(params): Params<DecisionParams>,
    Valid(input): Valid<EditCommitteeDecision>,
) -> laravel::Result<Redirect> {
    let decision = held(&user, &committee, params.decision).await?;

    answer(actions::committees::update_decision(&user, &committee, &decision, input).await?)
}

pub async fn destroy(
    user: Authenticated<User>,
    committee: Committee,
    Params(params): Params<DecisionParams>,
) -> laravel::Result<Redirect> {
    let decision = held(&user, &committee, params.decision).await?;

    actions::committees::remove_decision(&user, &committee, &decision).await?;

    Ok(Redirect::back())
}

async fn held(user: &User, committee: &Committee, decision: Uuid) -> laravel::Result<CommitteeDecision> {
    user.authorize(CommitteePolicy::update, committee).await?;

    CommitteeDecision::query()
        .filter(
            CommitteeDecision::id.eq(decision)
                & CommitteeDecision::committee_id.eq(committee.id)
                & CommitteeDecision::live(),
        )
        .first_or_fail()
        .await
}

fn answer(write: DecisionWrite) -> laravel::Result<Redirect> {
    match write {
        DecisionWrite::Done { .. } => Ok(Redirect::back()),
        DecisionWrite::DuplicateCode => invalid!(reference_code => "duplicate"),
        DecisionWrite::Stale => invalid!(revision => "conflict"),
        DecisionWrite::CommitteeDeleted => invalid!(committee_id => "deleted"),
        DecisionWrite::InvalidSourceNote => invalid!(source_note_id => "invalid"),
    }
}
