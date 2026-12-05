use std::collections::HashMap;

use laravel::db::{self, Condition};
use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::config::workspace::Workspace;
use crate::models::{Comment, CommentLike, User};

#[laravel::input]
#[validate(authenticated)]
pub struct NewComment {
    #[validate(required, max_length(5000))]
    pub body: String,
}

#[derive(Debug, Serialize)]
pub struct Author {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Posted {
    pub id: Uuid,
    pub author: Option<Author>,
    pub body: String,
    pub created_at: Timestamp,
    pub pinned: bool,
    pub likes: usize,
    pub liked: bool,
}

pub async fn add(user: &User, entity_type: &str, entity_id: Uuid, input: NewComment) -> laravel::Result<()> {
    create!(Comment {
        entity_type: entity_type,
        entity_id: entity_id,
        body: input.body,
        created_by: user.id,
    })
    .await?;

    Ok(())
}

pub async fn like(user: &User, comment: &Comment) -> laravel::Result<()> {
    if !CommentLike::query().filter(mine(user, comment)).exists().await? {
        create!(CommentLike {
            comment_id: comment.id,
            user_id: user.id,
        })
        .await?;
    }

    Ok(())
}

pub async fn unlike(user: &User, comment: &Comment) -> laravel::Result<()> {
    CommentLike::query().filter(mine(user, comment)).delete().await?;

    Ok(())
}

fn mine(user: &User, comment: &Comment) -> Condition {
    CommentLike::comment_id.eq(comment.id) & CommentLike::user_id.eq(user.id)
}

pub fn max_pinned() -> usize {
    laravel::config().section::<Workspace>().max_pinned_comments
}

pub async fn pin(comment: &Comment, pinned: bool) -> laravel::Result<()> {
    let of = |ids: Vec<Uuid>| Comment::query().filter(Comment::id.is_in(&ids)).update();

    if !pinned {
        of(vec![comment.id]).pinned_at(None::<Timestamp>).await?;

        return Ok(());
    }

    // A record holds only so many pins: one more takes the place of the oldest.
    let room = max_pinned().saturating_sub(1);
    let pushed_out: Vec<Uuid> = Comment::query()
        .filter(
            Comment::entity_type.eq(&comment.entity_type)
                & Comment::entity_id.eq(comment.entity_id)
                & Comment::id.ne(comment.id)
                & Comment::pinned_at.is_not_null(),
        )
        .order_by(Comment::pinned_at.desc())
        .get()
        .await?
        .into_iter()
        .skip(room)
        .map(|other| other.id)
        .collect();

    db::transaction(async |_| {
        of(pushed_out).pinned_at(None::<Timestamp>).await?;
        of(vec![comment.id]).pinned_at(laravel::now()).await?;

        Ok(())
    })
    .await
}

pub async fn list(entity_type: &str, entity_id: Uuid, viewer: &User) -> laravel::Result<Vec<Posted>> {
    let mut comments = Comment::query()
        .filter(Comment::entity_type.eq(entity_type) & Comment::entity_id.eq(entity_id))
        .order_by(Comment::id.desc())
        .limit(100)
        .get()
        .await?;

    // Pinned comments lead; within each group the newest is first.
    comments.sort_by_key(|comment| comment.pinned_at.is_none());

    let ids: Vec<Uuid> = comments.iter().map(|comment| comment.id).collect();
    let likes = CommentLike::query()
        .filter(CommentLike::comment_id.is_in(&ids))
        .get()
        .await?;
    let authors: Vec<Uuid> = comments.iter().filter_map(|comment| comment.created_by).collect();
    let names: HashMap<Uuid, String> = User::query()
        .filter(User::id.is_in(&authors))
        .get()
        .await?
        .into_iter()
        .map(|user| (user.id, user.name))
        .collect();

    Ok(comments
        .into_iter()
        .map(|comment| Posted {
            id: comment.id,
            author: comment
                .created_by
                .and_then(|id| names.get(&id).map(|name| Author { id, name: name.clone() })),
            body: comment.body,
            created_at: comment.created_at,
            pinned: comment.pinned_at.is_some(),
            likes: likes.iter().filter(|like| like.comment_id == comment.id).count(),
            liked: likes
                .iter()
                .any(|like| like.comment_id == comment.id && like.user_id == viewer.id),
        })
        .collect())
}
