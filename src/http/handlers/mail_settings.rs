use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::actions::mail_settings::Server;
use crate::mail::is_blocked_host;
use crate::models::{MailSettingsPolicy, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authorize(MailSettingsPolicy::update))]
pub struct SaveMailSettings {
    // A host name: no scheme, port or path.
    #[transform(lowercase)]
    #[validate(
        required,
        max_length(253),
        regex(r"\A[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*\z")
    )]
    pub host: String,
    #[validate(required, min_value(1), max_value(65535))]
    pub port: i64,
    #[validate(max_length(320))]
    pub username: Option<String>,
    /// Left empty, the saved password is kept.
    #[validate(max_length(1024))]
    pub password: Option<String>,
    #[validate(required, email, max_length(320))]
    pub from_address: String,
}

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
    if is_blocked_host(&input.host) {
        invalid!(host => "invalid");
    }

    actions::mail_settings::save(
        &user,
        Server {
            host: input.host,
            port: input.port,
            username: input.username.unwrap_or_default(),
            password: input.password,
            from_address: input.from_address,
        },
    )
    .await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(MailSettingsPolicy::update, ()).await?;

    actions::mail_settings::remove(&user).await?;

    Ok(Redirect::back())
}
