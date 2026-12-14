use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::models::{SettingPolicy, User};
use crate::support::locale::Locale;

/// NOTIF-B31: which kinds show in the app and which are emailed. It is saved as any other setting is.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(SettingPolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/Notifications",
        props! {
            settings => actions::settings::all().await?,
            mail_ready => actions::mail_settings::can_send().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}
