use laravel::prelude::*;

use crate::actions::ai_settings::{self, MemberAiStatus};
use crate::models::User;

/// AI-B01, AI-B03: member-facing AI status & visible destinations. Guarded by `ensure_ai_enabled` (404 while off).
pub async fn show(_user: Authenticated<User>) -> laravel::Result<Json<MemberAiStatus>> {
    Ok(Json(ai_settings::member_status().await?))
}
