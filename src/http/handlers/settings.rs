use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::models::{SettingPolicy, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authorize(SettingPolicy::update))]
pub struct UpdateSetting {
    #[validate(required, max_length(100))]
    key: String,
    #[serde(default)]
    value: serde_json::Value,
}

/// ADMIN-B07: the Workspace settings page: the workspace itself, the wallpaper and data retention.
pub async fn index(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(SettingPolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/Settings",
        props! {
            settings => actions::settings::all().await?,
            // Only this page has the principal's row, which needs the directory.
            people => actions::people::directory().await?,
            messages => messages(&request),
        },
    ))
}

/// The settings of one part of the product sit on that part's page, each a view over the same registry.
pub(super) async fn page(user: &User, request: &Request, component: &'static str) -> laravel::Result<Page> {
    user.authorize(SettingPolicy::view_any, ()).await?;

    Ok(inertia::render(
        component,
        props! {
            settings => actions::settings::all().await?,
            messages => messages(request),
        },
    ))
}

fn messages(request: &Request) -> serde_json::Value {
    Locale::of(request).messages(&["common", "admin", "tasks", "notes", "kpis", "errors"])
}

pub async fn update(user: Authenticated<User>, Valid(input): Valid<UpdateSetting>) -> laravel::Result<Redirect> {
    if let Err(reason) = actions::settings::update(&user, &input.key, &input.value).await? {
        invalid!(value => reason);
    }

    Ok(Redirect::back())
}
