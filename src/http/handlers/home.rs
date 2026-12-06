use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::actions;
use crate::support::locale::Locale;

#[laravel::auth::page(home)]
pub async fn show(request: Request) -> laravel::Result<Page> {
    Ok(inertia::render(
        "Home",
        props! {
            today => crate::support::tasks::today()?,
            // A write from the page asks only for its own props, so the summary is built only when wanted...
            home => inertia::lazy(actions::home::summary),
            // The rows reuse the task check and the KPI chip, which speak in their own modules' words.
            messages => Locale::of(&request).messages(&["common", "home", "tasks", "kpis", "errors"]),
        },
    ))
}
