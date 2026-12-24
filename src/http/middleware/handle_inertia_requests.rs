use laravel::context;
use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use laravel::task;

use crate::actions;
use crate::models::{User, UserPolicy};
use crate::support::locale::Locale;
use crate::support::settings::{
    AI_ENABLED, AI_SEMANTIC_SEARCH_ENABLED, ARABIC_NUMERALS, NAME, THEME, USER_NUMERALS, WALLPAPER,
};

pub struct HandleInertiaRequests;

#[derive(serde::Serialize)]
struct Nav {
    tasks: u64,
    /// NOTIF-B04: the bell's number.
    notifications: u64,
    /// VOICE-B09: pending or awaiting-review private voice captures (0 when AI is off).
    voice: u64,
}

async fn nav(user: Option<User>, ai_enabled: bool) -> laravel::Result<Option<Nav>> {
    let Some(user) = user else {
        return Ok(None);
    };

    let viewer = user.viewer_scope().await?;
    let (tasks, notifications, voice) = task::try_join!(
        actions::tasks::open_count(viewer),
        actions::notifications::unread_count(user.id, viewer),
        async {
            if ai_enabled {
                actions::voice_captures::pending_count(user.id).await
            } else {
                Ok(0)
            }
        },
    )?;

    Ok(Some(Nav {
        tasks,
        notifications,
        voice,
    }))
}

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        let locale = Locale::of(request);
        let user: Option<User> = request.user().await?;

        let nav_user = user.clone();
        let setting =
            |key: &str, otherwise: &str| context::get_hidden::<String>(key).unwrap_or_else(|| otherwise.to_owned());
        let numerals = match context::get_hidden::<String>(USER_NUMERALS).as_deref() {
            Some("arabic") => "arabic",
            Some("western") => "western",
            _ if context::get_hidden::<bool>(ARABIC_NUMERALS).unwrap_or(false) => "arabic",
            _ => "western",
        };

        let can_administer = match &user {
            Some(user) => user.can(UserPolicy::view_any, ()).await?,
            None => false,
        };

        let ai_enabled = context::get_hidden::<bool>(AI_ENABLED).unwrap_or(false);
        let semantic_search_enabled =
            ai_enabled && context::get_hidden::<bool>(AI_SEMANTIC_SEARCH_ENABLED).unwrap_or(false);

        Ok(props! {
            // ADMIN-B07: the workspace's name is a setting once an administrator saved one.
            name => setting(NAME, &laravel::config().app.name),
            user => user.as_ref().map(|user| serde_json::json!({
                "id": user.id, "name": user.name, "email": user.email, "can_administer": can_administer,
                // ADMIN-B58: an administrator sees in the sidebar that a new release waits.
                "update_available": can_administer && actions::updater::announced(),
            })),
            // ACCT-B04: the theme is the member's own, read on the server for every page; dark until they choose.
            theme => setting(THEME, "dark"),
            // ADMIN-B42: every page carries the workspace's wallpaper on <html>.
            wallpaper => setting(WALLPAPER, "jade"),
            // AI-B01: off by default; member-facing AI UI stays hidden while false.
            ai_enabled => ai_enabled,
            // AI-B15, SEARCH-B14: progressive semantic palette runs only when both AI and semantic search are on.
            semantic_search_enabled => semantic_search_enabled,
            numerals => numerals,
            locale => locale.code(),
            dir => locale.dir(),
            messages => locale.messages(&["common", "home", "errors"]),
            // TASKS-B17: counted when the page renders, after the handler's own writes...
            nav => inertia::lazy(async move || nav(nav_user, ai_enabled).await),
            // NOTIF-B07: the bell's lines, read only when the bell is opened.
            notices => inertia::optional(async move || match user {
                Some(user) => actions::notifications::preview(&user).await.map(Some),
                None => Ok(None),
            }),
        })
    }

    fn configure(&self, config: inertia::Config) -> inertia::Config {
        let url = &laravel::config().app.url;
        let secure_context =
            url.starts_with("https://") || url.starts_with("http://localhost") || url.starts_with("http://127.0.0.1");

        config.encrypt_history(secure_context)
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
