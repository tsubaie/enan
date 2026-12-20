use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::actions;
use crate::models::{SettingPolicy, User};
use crate::support::locale::Locale;

#[laravel::input]
#[validate(authorize(SettingPolicy::update))]
pub struct ChooseMethods {
    #[validate(required, min_items(1), max_items(4))]
    methods: Vec<String>,
}

/// ADMIN-B64: the workspace's ways in.
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    user.authorize(SettingPolicy::view_any, ()).await?;

    Ok(inertia::render(
        "admin/SignIn",
        props! {
            methods => actions::sign_in_methods::status().await?,
            google => actions::sign_in_methods::google_status().await?,
            google_redirect => laravel::url::route(super::google_sign_ins::show, ())?,
            messages => Locale::of(&request).messages(&["common", "admin", "errors"]),
        },
    ))
}

pub async fn update(user: Authenticated<User>, Valid(input): Valid<ChooseMethods>) -> laravel::Result<Redirect> {
    let methods = serde_json::json!(input.methods);

    if let Err(reason) = actions::settings::update(&user, "auth.sign_in_methods", &methods).await? {
        invalid!(methods => reason);
    }

    Ok(Redirect::back())
}
