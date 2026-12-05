use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::actions::mail_settings::SaveMailSettings;
use crate::models::{MailSettingsPolicy, User};
use crate::support::locale::Locale;

/// ADMIN-B60: the mail server, and whether it is set up here, on the server, or not at all.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(MailSettingsPolicy::view, ()).await?;

    Ok(inertia::render(
        "admin/Mail",
        props! {
            mail => actions::mail_settings::status().await?,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}

pub async fn update(user: Authenticated<User>, Valid(input): Valid<SaveMailSettings>) -> laravel::Result<Redirect> {
    actions::mail_settings::save(&user, input).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(MailSettingsPolicy::update, ()).await?;

    actions::mail_settings::remove(&user).await?;

    Ok(Redirect::back())
}
