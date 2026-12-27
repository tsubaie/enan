use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::ai_settings::SemanticSearchAction;
use crate::models::{AiSettingsPolicy, User};

#[laravel::input]
#[validate(authorize(AiSettingsPolicy::update))]
pub struct UpdateSemanticSearch {
    #[validate(required, one_of(["enable", "disable", "pause", "resume", "refine", "stop_refining", "aliases", "stop_aliases", "rerank", "stop_rerank"]))]
    pub action: String,
    #[validate(max_length(64))]
    pub target: Option<String>,
}

/// AI-B15: approve/enable, disable, pause, or resume semantic search & indexing.
pub async fn update(user: Authenticated<User>, Valid(input): Valid<UpdateSemanticSearch>) -> laravel::Result<Redirect> {
    if matches!(
        input.action.as_str(),
        "refine" | "stop_refining" | "aliases" | "stop_aliases" | "rerank" | "stop_rerank"
    ) {
        let target = match (input.action.as_str(), input.target.as_deref()) {
            ("refine" | "aliases" | "rerank", Some(target)) => Some(target),
            ("stop_refining" | "stop_aliases" | "stop_rerank", _) => None,
            _ => invalid!(semantic_search => "destination_changed"),
        };
        let result = if matches!(input.action.as_str(), "rerank" | "stop_rerank") {
            actions::ai_settings::approve_rerank(&user, target).await?
        } else if matches!(input.action.as_str(), "aliases" | "stop_aliases") {
            actions::ai_settings::approve_aliases(&user, target).await?
        } else {
            actions::ai_settings::approve_search_text(&user, target).await?
        };
        return match result {
            Ok(()) => Ok(Redirect::back()),
            Err(reason) => invalid!(semantic_search => reason),
        };
    }
    let action = match input.action.as_str() {
        "enable" => SemanticSearchAction::ApproveAndEnable,
        "disable" => SemanticSearchAction::Disable,
        "pause" => SemanticSearchAction::Pause,
        "resume" => SemanticSearchAction::Resume,
        _ => invalid!(action => "invalid"),
    };

    match actions::ai_settings::update_semantic_search(&user, action).await? {
        Ok(()) => Ok(Redirect::back()),
        Err(reason) => invalid!(semantic_search => reason),
    }
}

/// AI-B15: clear stored semantic index entries and record the audit entry.
pub async fn destroy(user: Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(AiSettingsPolicy::update, ()).await?;

    actions::ai_settings::clear_semantic_index(&user).await?;
    inertia::flash("semantic_index_cleared", true)?;

    Ok(Redirect::back())
}
