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
    page(&user, &request, "admin/Settings").await
}

/// The settings of one part of the product sit on that part's page, each a view over the same registry.
pub async fn page(user: &User, request: &Request, component: &'static str) -> laravel::Result<Page> {
    user.authorize(SettingPolicy::view_any, ()).await?;

    Ok(inertia::render(
        component,
        props! {
            settings => actions::settings::all().await?,
            people => inertia::lazy(actions::people::directory),
            messages => Locale::of(request).messages(&["common", "admin", "tasks", "notes", "kpis", "errors"]),
        },
    ))
}

pub async fn update(user: Authenticated<User>, Valid(input): Valid<UpdateSetting>) -> laravel::Result<Redirect> {
    if let Err(reason) = actions::settings::update(&user, &input.key, &input.value).await? {
        invalid!(value => reason);
    }

    Ok(Redirect::back())
}
