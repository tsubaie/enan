use laravel::prelude::*;
use laravel::str::Uuid;

use crate::actions;
use crate::models::{Comment, CommentPolicy, Kpi, KpiPolicy, Person, PersonPolicy, Task, TaskPolicy, User};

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

/// What the page and the connector (MCP-B18) both do with a new comment.
pub async fn add(user: &User, input: NewComment) -> laravel::Result<()> {
    commentable(user, &input.entity_type, input.entity_id).await?;

    actions::comments::add(user, input.entity_type, input.entity_id, input.body).await
}

pub async fn store(user: Authenticated<User>, Valid(input): Valid<NewComment>) -> laravel::Result<Redirect> {
    add(&user, input).await?;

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
pub(super) async fn commentable(user: &User, kind: &str, id: Uuid) -> laravel::Result<()> {
    match kind {
        "task" => {
            let task = Task::find(id).await?.or_abort(404)?;

            user.authorize(TaskPolicy::comment, &task).await
        }
        "person" => {
            let person = Person::find(id).await?.or_abort(404)?;

            user.authorize(PersonPolicy::comment, &person).await
        }
        "kpi" => {
            let kpi = Kpi::find(id).await?.or_abort(404)?;

            user.authorize(KpiPolicy::comment, &kpi).await
        }
        _ => laravel::abort!(404),
    }
}
