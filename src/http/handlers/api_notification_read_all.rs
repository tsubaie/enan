use laravel::prelude::*;

use super::api_notifications::{Unread, unread};
use super::notification_read_all::ReadAll;
use crate::actions::{self, idempotency};
use crate::models::User;

/// MOBILE-B29: sent again, it leaves alone what has arrived since. The record of the edit is the member.
pub async fn store(user: Authenticated<User>, request: Request) -> laravel::Result<Json<Unread>> {
    idempotency::once(&user, &request, user.id, async || {
        let input: ReadAll = request.validate().await?;

        actions::notifications::mark_all_read(&user, input.kind.unwrap_or_default()).await
    })
    .await?;

    unread(&user).await
}
