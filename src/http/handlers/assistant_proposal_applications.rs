use laravel::prelude::*;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::actions::assistant::{self, AssistantError};
use crate::actions::assistant_proposals::{self, ProposalActionError};
use crate::http::handlers::assistant::refused;
use crate::models::{AssistantProposal, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authenticated)]
pub struct ApplyProposalInput {
    #[serde(default)]
    pub edits: Option<Value>,
}

/// ASST-W02, ASST-W04: apply one server-stored Action Proposal Card (optionally with edited fields).
pub async fn store(
    Authenticated(user): Authenticated<User>,
    proposal: AssistantProposal,
    input: ValidRequest<ApplyProposalInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(refused(locale, AssistantError::Disabled));
    }

    match assistant_proposals::apply(&user, proposal, input.edits.clone()).await? {
        Ok(view) => Ok(Json(json!({ "proposal": view })).into_response()),
        Err(error) => Ok(error_response(locale, error)),
    }
}

/// ASST-W06: reverse an applied Action Proposal Card (8-second Undo toast).
pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    proposal: AssistantProposal,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(refused(locale, AssistantError::Disabled));
    }

    match assistant_proposals::undo(&user, proposal).await? {
        Ok(view) => Ok(Json(json!({ "proposal": view })).into_response()),
        Err(error) => Ok(error_response(locale, error)),
    }
}

/// Why a card was not changed, in the reader's language.
pub(super) fn error_response(locale: Locale, error: ProposalActionError) -> Response {
    match error {
        ProposalActionError::AlreadySettled => (
            StatusCode::CONFLICT,
            Json(json!({
                "code": "already_settled",
                "message": locale.message("assistant", "proposalAlreadySettled"),
            })),
        )
            .into_response(),
        ProposalActionError::PermissionDenied(proposal) => (
            StatusCode::FORBIDDEN,
            Json(json!({
                "code": "permission_denied",
                "message": locale.message("assistant", "proposalPermissionDenied"),
                "proposal": proposal,
            })),
        )
            .into_response(),
        ProposalActionError::ValidationFailed { field, proposal } => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({
                "code": "validation_failed",
                "field": field,
                "message": locale.message("assistant", "proposalValidationFailed"),
                "proposal": proposal,
            })),
        )
            .into_response(),
        ProposalActionError::Stale(proposal) => (
            StatusCode::CONFLICT,
            Json(json!({
                "code": "stale",
                "message": locale.message("assistant", "proposalStale"),
                "proposal": proposal,
            })),
        )
            .into_response(),
        ProposalActionError::NotFound(proposal) => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "code": "not_found",
                "message": locale.message("assistant", "peekUnavailable"),
                "proposal": proposal,
            })),
        )
            .into_response(),
        ProposalActionError::UndoConflict { target } => (
            StatusCode::CONFLICT,
            Json(json!({
                "code": "undo_conflict",
                "message": locale.message("assistant", "proposalUndoConflict"),
                "target": target,
            })),
        )
            .into_response(),
    }
}
