use laravel::prelude::*;
use schemars::JsonSchema;

use crate::actions;
use crate::actions::notifications::KindGroup;
use crate::models::User;

#[laravel::input]
#[derive(JsonSchema)]
#[validate(authenticated)]
pub struct ReadAll {
    pub kind: Option<KindGroup>,
}

/// NOTIF-B08: every unread line of the member's, or those of one kind.
pub async fn store(user: Authenticated<User>, Valid(input): Valid<ReadAll>) -> laravel::Result<Redirect> {
    actions::notifications::mark_all_read(&user, input.kind.unwrap_or_default()).await?;

    Ok(Redirect::back())
}
