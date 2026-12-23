use laravel::http::StatusCode;
use laravel::prelude::*;

use crate::actions::proposals;
use crate::models::{AiProposal, User};

/// AI-B08: dismiss a pending AI proposal owned by the caller.
pub async fn destroy(user: Authenticated<User>, ai_proposal: AiProposal) -> laravel::Result<StatusCode> {
    proposals::dismiss(&user, &ai_proposal).await?;

    Ok(StatusCode::NO_CONTENT)
}
