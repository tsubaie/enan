use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions::proposals::{self, CommitInput, CommitItem, CommitOutcome};
use crate::models::User;

#[laravel::input]
#[validate(authenticated)]
pub struct CommitAiProposals {
    #[validate(required)]
    pub run_id: Uuid,
    #[validate(required)]
    pub items: Vec<CommitItem>,
    pub unlink_orphaned_children: Option<bool>,
}

/// AI-B08, AI-B09: atomically commit selected AI proposals and return deterministic entity IDs.
pub async fn store(
    user: Authenticated<User>,
    Valid(input): Valid<CommitAiProposals>,
) -> laravel::Result<Json<CommitOutcome>> {
    let outcome = proposals::commit(
        &user,
        CommitInput {
            run_id: input.run_id,
            items: input.items,
            unlink_orphaned_children: input.unlink_orphaned_children.unwrap_or(false),
        },
    )
    .await?;

    Ok(Json(outcome))
}
