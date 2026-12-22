use laravel::prelude::*;

use crate::actions;
use crate::actions::comments::NewComment;
use crate::models::{Comment, CommentPolicy, User};

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewComment>) -> laravel::Result<Redirect> {
    actions::comments::add(&user, input).await?;

    Ok(Redirect::back())
}

/// EP-B55: its writer or an administrator deletes a comment, on a record that still takes comments.
pub async fn destroy(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    actions::comments::commentable(&user, &comment.entity_type, comment.entity_id).await?;
    user.authorize(CommentPolicy::delete, &comment).await?;

    actions::comments::remove(&comment).await?;

    Ok(Redirect::back())
}
