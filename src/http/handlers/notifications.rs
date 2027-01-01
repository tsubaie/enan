use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use schemars::JsonSchema;
use serde::Serialize;

use crate::actions;
use crate::actions::notifications::{FeedQuery, KindGroup};
use crate::models::User;
use crate::support::locale::Locale;

#[laravel::query]
#[derive(JsonSchema)]
pub struct NotificationFilters {
    unread: Option<bool>,
    kind: Option<KindGroup>,
}

impl NotificationFilters {
    pub fn query(&self) -> FeedQuery {
        FeedQuery {
            unread: self.unread.unwrap_or(false),
            group: self.kind.unwrap_or_default(),
        }
    }
}

#[derive(Serialize)]
struct Applied {
    unread: bool,
    kind: KindGroup,
}

/// NOTIF-B09: the member's own lines. No route of the feed takes a user id (NOTIF-I03).
pub async fn index(
    user: Authenticated<User>,
    Query(filters): Query<NotificationFilters>,
    request: Request,
) -> laravel::Result<Page> {
    let query = filters.query();

    Ok(inertia::render(
        "notifications/Index",
        props! {
            // The shell asks for its numbers every minute through this handler; the list is read only when shown.
            feed => inertia::lazy(async move || actions::notifications::feed(&user, query).await),
            filters => Applied { unread: query.unread, kind: query.group },
            messages => Locale::of(&request).messages(&["common", "notifications", "errors"]),
        },
    ))
}
