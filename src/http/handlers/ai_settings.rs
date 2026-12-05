use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::models::{AiCredentialPolicy, User};
use crate::support::locale::Locale;
use crate::support::settings::AI_CAPABILITIES;

/// ADMIN-B45: the AI page: the connection, the features and the models.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(AiCredentialPolicy::view, ()).await?;

    Ok(inertia::render(
        "admin/Ai",
        props! {
            ai => actions::ai::status().await?,
            capabilities => AI_CAPABILITIES,
            settings => actions::settings::all().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "ai", "errors"]),
        },
    ))
}
