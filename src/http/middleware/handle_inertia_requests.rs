use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::support::locale::Locale;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let locale = Locale::of(request);

        Ok(props! {
            name => laravel::config().app.name.clone(),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
            locale => locale.code(),
            dir => locale.dir(),
            messages => locale.messages(&["common", "home"]),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
