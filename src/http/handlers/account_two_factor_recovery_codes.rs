use laravel::auth::TwoFactor;
use laravel::inertia::Inertia;
use laravel::prelude::*;
use serde_json::json;

use super::account_two_factor::REVEAL_CODES_FLASH;
use crate::actions::audit;
use crate::models::User;

pub async fn store(
    user: Authenticated<User>,
    two_factor: TwoFactor<User>,
    inertia: Inertia,
    request: Request,
) -> laravel::Result<Redirect> {
    if !user.has_two_factor() {
        laravel::abort!(404);
    }

    two_factor.regenerate_recovery_codes().await?;
    audit::record_change(
        Some(&user),
        "user.two_factor_recovery_codes_regenerated",
        user.id,
        json!({}),
    )
    .await?;
    request.session()?.flash(REVEAL_CODES_FLASH, true);
    inertia.clear_history();

    Ok(Redirect::back())
}
