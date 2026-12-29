use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::models::{AiSettingsPolicy, User};
use crate::support::locale::Locale;

/// ASST-B03: Administration -> Executive Assistant settings (toggles, monthly caps, and avatar).
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(AiSettingsPolicy::view, ()).await?;

    Ok(inertia::render(
        "admin/Assistant",
        props! {
            settings => actions::settings::all().await?,
            ai => actions::ai_settings::overview().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "assistant", "errors"]),
        },
    ))
}
