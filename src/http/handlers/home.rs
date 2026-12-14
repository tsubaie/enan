use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::models::User;
use crate::support::locale::Locale;

#[laravel::auth::page(home)]
pub async fn show(user: Authenticated<User>, request: Request) -> laravel::Result<Page> {
    let viewer = user.viewer_scope().await?;

    Ok(inertia::render(
        "Home",
        props! {
            today => crate::support::tasks::today()?,
            // A write from the page asks only for its own props, so the summary is built only when wanted...
            home => inertia::lazy(async move || actions::home::summary(viewer).await),
            // The rows reuse the task check and the KPI chip, which speak in their own modules' words.
            messages => Locale::of(&request).messages(&["common", "home", "tasks", "kpis", "errors"]),
        },
    ))
}
