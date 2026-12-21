use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::models::{Comment, CommentPolicy, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewComment {
    /// The kind of record the comment sits on, as the comments table names it: `task`, `person`, `kpi`.
    #[validate(required, max_length(50))]
    pub entity_type: String,
    #[validate(required)]
    pub entity_id: Uuid,
    #[validate(required, max_length(1000))]
    pub body: String,
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewComment>) -> laravel::Result<Redirect> {
    commentable(&user, &input.entity_type, input.entity_id).await?;

    actions::comments::add(&user, input.entity_type, input.entity_id, input.body).await?;

    Ok(Redirect::back())
}

/// EP-B55: its writer or an administrator deletes a comment, on a record that still takes comments.
pub async fn destroy(user: Authenticated<User>, comment: Comment) -> laravel::Result<Redirect> {
    commentable(&user, &comment.entity_type, comment.entity_id).await?;
    user.authorize(CommentPolicy::delete, &comment).await?;

    actions::comments::remove(&comment).await?;

    Ok(Redirect::back())
}

/// The record a comment sits on must exist, be of a kind that takes comments, and let this member comment.
pub(super) async fn commentable(user: &Authenticated<User>, kind: &str, id: Uuid) -> laravel::Result<()> {
    actions::comments::authorize_parent(user, kind, id).await
}
