use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::models::User;
use crate::services::tasks::TaskService;
use crate::support::locale::Locale;

pub struct HandleInertiaRequests;

/// What the sidebar says beside its destinations.
#[derive(serde::Serialize)]
struct Nav {
    tasks: u64,
}

async fn nav(signed_in: bool) -> laravel::Result<Option<Nav>> {
    if !signed_in {
        return Ok(None);
    }

    let tasks = laravel::resolve::<dyn TaskService>().await?.open_count().await?;

    Ok(Some(Nav { tasks }))
}

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let locale = Locale::of(request);
        let user: Option<User> = request.user().await?;

        let signed_in = user.is_some();

        Ok(props! {
            name => laravel::config().app.name.clone(),
            user => user.map(|user| serde_json::json!({ "name": user.name, "email": user.email })),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            locale => locale.code(),
            dir => locale.dir(),
            messages => locale.messages(&["common", "home", "errors"]),
            // TASKS-B17: counted when the page renders, after the handler's own writes...
            nav => inertia::lazy(async move || nav(signed_in).await),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
