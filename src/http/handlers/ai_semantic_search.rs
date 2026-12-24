use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::ai_settings::SemanticSearchAction;
use crate::models::{AiSettingsPolicy, User};

#[laravel::input]
#[validate(authorize(AiSettingsPolicy::update))]
pub struct UpdateSemanticSearch {
    #[validate(required, one_of(["enable", "disable", "pause", "resume"]))]
    pub action: String,
}

/// AI-B15: approve/enable, disable, pause, or resume semantic search & indexing.
pub async fn update(user: Authenticated<User>, Valid(input): Valid<UpdateSemanticSearch>) -> laravel::Result<Redirect> {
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
