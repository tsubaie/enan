use laravel::prelude::*;
use schemars::JsonSchema;

use crate::actions::committees::{self, DecisionDetail};
use crate::actions::idempotency;
use crate::models::{Committee, CommitteeDecision, DecisionStatus, User};

#[laravel::input]
#[derive(JsonSchema)]
#[validate(authenticated)]
pub struct EditDecision {
    #[validate(required)]
    pub revision: i64,
    #[validate(required)]
    pub status: DecisionStatus,
}

/// MOBILE-B26: a decision by its own ID, for a phone that has it from Home or a search.
pub async fn show(user: Authenticated<User>, decision: CommitteeDecision) -> laravel::Result<Json<DecisionDetail>> {
    let committee = committees::committee_of(&user, &decision).await?;

    record(&user, &committee, &decision).await
}

pub async fn update(
    user: Authenticated<User>,
    decision: CommitteeDecision,
    request: Request,
) -> laravel::Result<Json<DecisionDetail>> {
    let committee = committees::committee_of(&user, &decision).await?;

    idempotency::once(&user, &request, decision.id, async || {
        let input: EditDecision = request.validate().await?;

        committees::change_decision_status(&user, &committee, &decision, input.revision, input.status).await
    })
    .await?;

    record(&user, &committee, &decision).await
}

async fn record(
    user: &User,
    committee: &Committee,
    decision: &CommitteeDecision,
) -> laravel::Result<Json<DecisionDetail>> {
    Ok(Json(
        committees::open_decision(user, committee, decision.id)
            .await?
            .or_abort(404)?,
    ))
}
