use laravel::context;
use laravel::inertia::{self, Props, props};
use laravel::prelude::*;

use crate::actions;
use crate::http::middleware::{ARABIC_NUMERALS, NAME, THEME, USER_NUMERALS, WALLPAPER};
use crate::models::User;
use crate::support::locale::Locale;

pub struct HandleInertiaRequests;

#[derive(serde::Serialize)]
struct Nav {
    tasks: u64,
}

async fn nav(signed_in: bool) -> laravel::Result<Option<Nav>> {
    if !signed_in {
        return Ok(None);
    }

    let tasks = actions::tasks::open_count().await?;

    Ok(Some(Nav { tasks }))
}

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let locale = Locale::of(request);
        let user: Option<User> = request.user().await?;

        let signed_in = user.is_some();
        let setting =
            |key: &str, otherwise: &str| context::get_hidden::<String>(key).unwrap_or_else(|| otherwise.to_owned());
        let numerals = match context::get_hidden::<String>(USER_NUMERALS).as_deref() {
            Some("arabic") => "arabic",
            Some("western") => "western",
            _ if context::get_hidden::<bool>(ARABIC_NUMERALS).unwrap_or(false) => "arabic",
            _ => "western",
        };

        Ok(props! {
            // ADMIN-B07: the workspace's name is a setting once an administrator saved one.
            name => setting(NAME, &laravel::config().app.name),
            user => user.map(|user| serde_json::json!({
                "name": user.name, "email": user.email, "is_admin": user.is_admin(),
            })),
            // ACCT-B04: the theme is the member's own, read on the server for every page; dark until they choose.
            theme => setting(THEME, "dark"),
            // ADMIN-B42: every page carries the workspace's wallpaper on <html>.
            wallpaper => setting(WALLPAPER, "jade"),
            numerals => numerals,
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
