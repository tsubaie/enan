use laravel::prelude::*;

use super::comments::commentable;
use crate::actions;
use crate::models::{Comment, User};

pub async fn store(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    commentable(&user, &comment.entity_type, comment.entity_id).await?;

    actions::comments::like(&user, &comment).await?;

    Ok(Redirect::back())
}

pub async fn destroy(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    commentable(&user, &comment.entity_type, comment.entity_id).await?;

    actions::comments::unlike(&user, &comment).await?;

    Ok(Redirect::back())
}
