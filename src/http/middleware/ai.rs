use laravel::http::{Next, Request, Response, middleware};
use laravel::prelude::*;

use crate::actions::ai_settings;
use crate::ai::providers;
use crate::models::User;

/// AI-B01, AI-B14: while AI is off, or for a member who may not use it, member AI endpoints behave as
/// if they do not exist (404).
#[middleware]
pub async fn ensure_ai_enabled(user: Authenticated<User>, request: Request, next: Next) -> laravel::Result<Response> {
    if !ai_settings::enabled().await? || !providers::allows(&user).await? {
        return Err(laravel::abort(404));
    }

    Ok(next.run(request).await)
}
