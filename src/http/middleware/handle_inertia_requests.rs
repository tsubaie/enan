use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::models::User;
use crate::support::locale::Locale;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let locale = Locale::of(request);
        let user: Option<User> = request.user().await?;

        Ok(props! {
            name => laravel::config().app.name.clone(),
            user => user.map(|user| serde_json::json!({ "name": user.name, "email": user.email })),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            locale => locale.code(),
            dir => locale.dir(),
            messages => locale.messages(&["common", "home", "errors"]),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
