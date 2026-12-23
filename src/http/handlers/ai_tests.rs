use std::str::FromStr;

use laravel::inertia;
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::http::handlers::ai_settings::SlotParams;
use crate::models::{AiSettingsPolicy, AiSlot, User};

/// AI-B01, AI-B02, AI-B04: explicit synthetic connection test for a configured AI provider slot.
pub async fn store(user: Authenticated<User>, Params(params): Params<SlotParams>) -> laravel::Result<Redirect> {
    user.authorize(AiSettingsPolicy::update, ()).await?;

    let Ok(slot) = AiSlot::from_str(&params.slot) else {
        return Err(laravel::abort(404));
    };

    match actions::ai_settings::test_slot(&user, slot).await? {
        Ok(outcome) => {
            inertia::flash(
                "ai_test_ok",
                serde_json::json!({
                    "slot": slot.as_str(),
                    "destination": outcome.destination_label,
                    "model": outcome.model,
                }),
            )?;
            Ok(Redirect::back())
        }
        Err(reason) => invalid!(ai_test => reason),
    }
}
