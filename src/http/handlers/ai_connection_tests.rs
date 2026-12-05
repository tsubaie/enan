use laravel::prelude::*;

use crate::actions;
use crate::models::{AiCredentialPolicy, User};

/// ADMIN-B23: tests the connection; the page reads the outcome from the AI status.
pub async fn store(user: Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(AiCredentialPolicy::update, ()).await?;

    actions::ai::test().await?;

    Ok(Redirect::back())
}
