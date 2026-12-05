use laravel::prelude::*;

use crate::actions;
use crate::actions::ai::SaveKey;
use crate::models::{AiCredentialPolicy, User};

/// ADMIN-B24: saves or replaces the key. It is never sent back.
pub async fn update(user: Authenticated<User>, Valid(input): Valid<SaveKey>) -> laravel::Result<Redirect> {
    actions::ai::save_key(&user, input).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(AiCredentialPolicy::update, ()).await?;

    actions::ai::remove_key(&user).await?;

    Ok(Redirect::back())
}
