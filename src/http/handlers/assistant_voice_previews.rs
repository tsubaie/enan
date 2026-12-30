use laravel::prelude::*;
use laravel::validation::ValidRequest;

use crate::actions::assistant_calls;
use crate::http::handlers::assistant::refused;
use crate::models::{AiSettingsPolicy, User};
use crate::support::locale::Locale;
use crate::support::settings::CALL_VOICES;

#[laravel::input]
#[validate(authorize(AiSettingsPolicy::update))]
pub struct VoicePreviewInput {
    #[validate(required, max_length(40))]
    pub voice: String,
    /// The browser's WebRTC offer.
    #[validate(required, max_length(20000))]
    pub offer: String,
}

/// ASST-C11: let an administrator hear a voice before choosing it.
pub async fn store(
    Authenticated(user): Authenticated<User>,
    input: ValidRequest<VoicePreviewInput>,
) -> laravel::Result<Response> {
    if !CALL_VOICES.contains(&input.voice.as_str()) {
        laravel::abort!(404);
    }
    let locale = Locale::of(input.request());

    Ok(
        match assistant_calls::preview(&user, &input.voice, &input.offer, locale).await? {
            Ok(preview) => Json(preview).into_response(),
            Err(error) => refused(locale, error),
        },
    )
}
