use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Deserialize;

use crate::ai::budget;
use crate::models::{AiSettingsPolicy, User};

#[derive(Deserialize)]
pub struct RunParams {
    pub run: Uuid,
}

#[laravel::input]
#[validate(authorize(AiSettingsPolicy::update))]
pub struct ReconcileAiRun {
    #[validate(min_value(0), max_value(10_000_000_000))]
    pub confirmed_micros: Option<u64>,
}

/// AI-B04: reconcile a timed-out (`uncertain`) AI run hold, settling the confirmed charge and releasing unused funds.
pub async fn store(
    user: Authenticated<User>,
    Params(params): Params<RunParams>,
    Valid(input): Valid<ReconcileAiRun>,
) -> laravel::Result<Redirect> {
    if !budget::reconcile_uncertain(params.run, input.confirmed_micros.unwrap_or(0), Some(&user)).await? {
        return Err(laravel::abort(404));
    }

    Ok(Redirect::back())
}
