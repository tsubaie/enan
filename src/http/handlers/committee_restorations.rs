use laravel::prelude::*;

use super::committees::answer;
use crate::actions;
use crate::actions::committees::DeleteCommittee;
use crate::models::{Committee, CommitteePolicy, User};

pub async fn store(
    user: Authenticated<User>,
    committee: Committee,
    Valid(input): Valid<DeleteCommittee>,
) -> laravel::Result<Redirect> {
    user.authorize(CommitteePolicy::restore, &committee).await?;

    answer(actions::committees::restore(&user, &committee, input).await?)
}
