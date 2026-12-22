use laravel::prelude::*;

use crate::actions;
use crate::models::{Comment, User};

pub async fn store(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    actions::comments::commentable(&user, &comment.entity_type, comment.entity_id).await?;

    actions::comments::pin(&comment, true).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    actions::comments::commentable(&user, &comment.entity_type, comment.entity_id).await?;

    actions::comments::pin(&comment, false).await?;

    Ok(Redirect::back())
}
