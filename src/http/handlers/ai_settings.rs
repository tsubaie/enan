use std::str::FromStr;

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;
use serde::Deserialize;

use crate::actions;
use crate::actions::ai_settings::ChooseError;
use crate::models::{AiProviderKind, AiSettingsPolicy, AiSlot, User};
use crate::support::locale::Locale;

#[derive(Deserialize)]
pub struct SlotParams {
    pub slot: String,
}

#[laravel::input]
#[validate(authorize(AiSettingsPolicy::update))]
pub struct ChooseAiModel {
    #[validate(
        required,
        one_of(["openrouter", "openai", "anthropic", "gemini", "elevenlabs", "ollama", "openai_compatible"])
    )]
    pub provider: String,
    #[validate(required, max_length(160))]
    pub model: String,
}

/// AI-B01..B04: Administration -> AI control plane. Always reachable by admins even when `ai.enabled = false`.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(AiSettingsPolicy::view, ()).await?;

    Ok(inertia::render(
        "admin/Ai",
        props! {
            settings => actions::settings::all().await?,
            ai => actions::ai_settings::overview().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}

pub async fn update(
    user: Authenticated<User>,
    Params(params): Params<SlotParams>,
    Valid(input): Valid<ChooseAiModel>,
) -> laravel::Result<Redirect> {
    let Ok(slot) = AiSlot::from_str(&params.slot) else {
        return Err(laravel::abort(404));
    };
    let Ok(provider) = AiProviderKind::from_str(&input.provider) else {
        invalid!(provider => "invalid");
    };

    match actions::ai_settings::choose_model(&user, slot, provider, &input.model).await? {
        Ok(()) => Ok(Redirect::back()),
        Err(ChooseError::UnsupportedModality) => invalid!(provider => "unsupported_modality"),
        Err(ChooseError::NotConnected) => invalid!(provider => "not_configured"),
        Err(ChooseError::Endpoint(code)) => invalid!(model => code),
    }
}

pub async fn destroy(user: Authenticated<User>, Params(params): Params<SlotParams>) -> laravel::Result<Redirect> {
    user.authorize(AiSettingsPolicy::update, ()).await?;

    let Ok(slot) = AiSlot::from_str(&params.slot) else {
        return Err(laravel::abort(404));
    };

    actions::ai_settings::remove_slot(&user, slot).await?;

    Ok(Redirect::back())
}
