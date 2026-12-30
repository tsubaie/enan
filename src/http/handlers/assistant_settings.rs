use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::models::{AiSettingsPolicy, User};
use crate::support::locale::Locale;
use crate::support::settings::ABOUT_ME;

/// ASST-B03: Administration -> Executive Assistant settings (toggles, monthly caps, and avatar), and the reader's
/// own About me (ASST-B13).
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(AiSettingsPolicy::view, ()).await?;

    let locale = Locale::of(&request);
    let person = actions::account::person(&user).await?;
    let my_name = person.map_or_else(|| user.name.clone(), |person| person.name);

    Ok(inertia::render(
        "admin/Assistant",
        props! {
            settings => actions::settings::all().await?,
            about_me => actions::account::preference(&user, ABOUT_ME).await?,
            my_name => my_name,
            reply_cost_micros => actions::assistant::reply_cost(&user).await?,
            // ASST-C01: without a voice service to call there is nothing to switch on.
            calls_ready => actions::assistant_calls::ready().await?,
            call_providers => actions::assistant_calls::providers().await?,
            // Asked of the service itself, which may take a moment.
            call_voices => inertia::defer(move || actions::assistant_calls::voices(locale)),
            ai => actions::ai_settings::overview().await?,
            messages => locale.messages(&["common", "admin", "assistant", "errors"]),
        },
    ))
}
