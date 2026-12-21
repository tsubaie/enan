use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde::Deserialize;

use crate::actions;
use crate::actions::committees::{EditCommitteeMember, MemberWrite, NewCommitteeMember};
use crate::models::{Committee, CommitteeMember, CommitteePolicy, User};

#[derive(Deserialize)]
pub struct MemberParams {
    member: Uuid,
}

pub async fn store(
    user: Authenticated<User>,
    committee: Committee,
    Valid(input): Valid<NewCommitteeMember>,
) -> laravel::Result<Redirect> {
    user.authorize(CommitteePolicy::update, &committee).await?;

    answer(actions::committees::add_member(&user, &committee, input).await?)
}

pub async fn update(
    user: Authenticated<User>,
    committee: Committee,
    Params(params): Params<MemberParams>,
    Valid(input): Valid<EditCommitteeMember>,
) -> laravel::Result<Redirect> {
    let member = held(&user, &committee, params.member).await?;

    answer(actions::committees::update_member(&user, &committee, &member, input).await?)
}

pub async fn destroy(
    user: Authenticated<User>,
    committee: Committee,
    Params(params): Params<MemberParams>,
) -> laravel::Result<Redirect> {
    let member = held(&user, &committee, params.member).await?;

    actions::committees::remove_member(&user, &committee, &member).await?;

    Ok(Redirect::back())
}

async fn held(user: &User, committee: &Committee, member: Uuid) -> laravel::Result<CommitteeMember> {
    user.authorize(CommitteePolicy::update, committee).await?;

    CommitteeMember::query()
        .filter(
            CommitteeMember::id.eq(member) & CommitteeMember::committee_id.eq(committee.id) & CommitteeMember::live(),
        )
        .first_or_fail()
        .await
}

fn answer(write: MemberWrite) -> laravel::Result<Redirect> {
    match write {
        MemberWrite::Done { .. } => Ok(Redirect::back()),
        MemberWrite::Duplicate => invalid!(name => "duplicate"),
        MemberWrite::Stale => invalid!(revision => "conflict"),
        MemberWrite::CommitteeDeleted => invalid!(committee_id => "deleted"),
    }
}
