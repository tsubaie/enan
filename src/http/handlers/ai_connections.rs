use std::str::FromStr;

use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::ai_settings::{ConnectError, ConnectInput};
use crate::models::{AiProviderKind, AiSettingsPolicy, User};

#[derive(serde::Deserialize)]
pub struct ProviderParams {
    pub provider: String,
}

#[laravel::input]
#[validate(authorize(AiSettingsPolicy::update))]
pub struct ConnectAiProvider {
    #[validate(max_length(500))]
    pub base_url: Option<String>,
    /// Stored encrypted; blank keeps the saved key for the same endpoint.
    #[validate(max_length(2048))]
    pub api_key: Option<String>,
}

/// AI-B02: connect a provider, after it has accepted the key.
pub async fn update(
    user: Authenticated<User>,
    Params(params): Params<ProviderParams>,
    Valid(input): Valid<ConnectAiProvider>,
) -> laravel::Result<Redirect> {
    let Ok(provider) = AiProviderKind::from_str(&params.provider) else {
        return Err(laravel::abort(404));
    };
    let input = ConnectInput {
        provider,
        base_url: input.base_url,
        api_key: input.api_key,
    };

    match actions::ai_settings::connect(&user, input).await? {
        Ok(()) => {
            inertia::flash("ai_connected", provider.as_str())?;
            Ok(Redirect::back())
        }
        Err(ConnectError::Endpoint(code)) => invalid!(base_url => code),
        Err(ConnectError::ApiKeyRequired) => invalid!(api_key => "required"),
        Err(ConnectError::Refused(code)) => invalid!(api_key => code),
    }
}

pub async fn destroy(user: Authenticated<User>, Params(params): Params<ProviderParams>) -> laravel::Result<Redirect> {
    user.authorize(AiSettingsPolicy::update, ()).await?;

    let Ok(provider) = AiProviderKind::from_str(&params.provider) else {
        return Err(laravel::abort(404));
    };

    actions::ai_settings::disconnect(&user, provider).await?;

    Ok(Redirect::back())
}
