use std::collections::HashMap;

use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::ValidRequest;
use serde_json::{Value, json};

use crate::actions::assistant;
use crate::actions::assistant_proposals::{self, ProposalActionError};
use crate::models::{AssistantProposal, AssistantTurn, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authenticated)]
pub struct ApplyProposalInput {
    #[serde(default)]
    pub edits: Option<Value>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct ApplyAllInput {
    #[serde(default)]
    pub edits_by_id: Option<Value>,
}

fn disabled(locale: Locale) -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "code": "assistant_disabled",
            "message": locale.message("assistant", "featureDisabled"),
        })),
    )
        .into_response()
}

fn error_response(locale: Locale, error: ProposalActionError) -> Response {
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
        ProposalActionError::NotFound => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "code": "not_found",
                "message": locale.message("assistant", "peekUnavailable"),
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

/// ASST-W02, ASST-W04: apply one server-stored Action Proposal Card (optionally with edited fields).
pub async fn apply(
    Authenticated(user): Authenticated<User>,
    proposal: AssistantProposal,
    input: ValidRequest<ApplyProposalInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    match assistant_proposals::apply_proposal(&user, proposal, input.edits.clone()).await? {
        Ok(view) => Ok(Json(json!({ "proposal": view })).into_response()),
        Err(error) => Ok(error_response(locale, error)),
    }
}

/// ASST-W02: discard one pending Action Proposal Card without changing any data.
pub async fn discard(
    Authenticated(user): Authenticated<User>,
    proposal: AssistantProposal,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    match assistant_proposals::discard_proposal(&user, proposal).await? {
        Ok(view) => Ok(Json(json!({ "proposal": view })).into_response()),
        Err(error) => Ok(error_response(locale, error)),
    }
}

/// ASST-W06: reverse an applied Action Proposal Card (8-second Undo toast).
pub async fn undo(
    Authenticated(user): Authenticated<User>,
    proposal: AssistantProposal,
    request: Request,
) -> laravel::Result<Response> {
    let locale = Locale::of(&request);
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    match assistant_proposals::undo_proposal(&user, proposal).await? {
        Ok(view) => Ok(Json(json!({ "proposal": view })).into_response()),
        Err(error) => Ok(error_response(locale, error)),
    }
}

/// ASST-W07: apply all remaining pending proposals in one multi-record turn.
pub async fn apply_all(
    Authenticated(user): Authenticated<User>,
    turn: AssistantTurn,
    input: ValidRequest<ApplyAllInput>,
) -> laravel::Result<Response> {
    let locale = Locale::of(input.request());
    if !assistant::chat_enabled_for(&user).await? {
        return Ok(disabled(locale));
    }

    let mut edits_by_id = HashMap::new();
    if let Some(map) = input.edits_by_id.as_ref().and_then(Value::as_object) {
        for (key, value) in map {
            if let Ok(id) = Uuid::parse_str(key) {
                edits_by_id.insert(id, value.clone());
            }
        }
    }

    let proposals = assistant_proposals::apply_all_for_turn(&user, &turn, edits_by_id).await?;
    Ok(Json(json!({ "proposals": proposals })).into_response())
}
