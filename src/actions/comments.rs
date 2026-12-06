use std::collections::HashMap;

use laravel::db::{self, Condition};
use laravel::model::create;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::config::workspace::Workspace;
use crate::events::CommentMentioned;
use crate::models::{Comment, CommentLike, NotificationSubject, Person, User};
use crate::support::notes::mentioned;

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
    /// EP-B55: the reader wrote it, or is an administrator.
    pub can_delete: bool,
}

pub async fn add(user: &User, input: NewComment) -> laravel::Result<()> {
    let mentions = mentions(&input).await?;

    create!(Comment {
        entity_type: input.entity_type,
        entity_id: input.entity_id,
        body: input.body,
        created_by: user.id,
    })
    .await?;

    if let Some((subject_type, person_ids)) = mentions {
        CommentMentioned {
            subject_type,
            subject_id: input.entity_id,
            person_ids,
            actor_id: user.id,
        }
        .dispatch()
        .await?;
    }

    Ok(())
}

/// EP-B54: the people a comment names, read the way a note's mentions are (NOTES-B08).
async fn mentions(input: &NewComment) -> laravel::Result<Option<(NotificationSubject, Vec<Uuid>)>> {
    let subject = match input.entity_type.as_str() {
        "task" => NotificationSubject::Task,
        "person" => NotificationSubject::Person,
        "kpi" => NotificationSubject::Kpi,
        _ => return Ok(None),
    };
    if !input.body.contains('@') {
        return Ok(None);
    }

    let people = Person::query().filter(Person::live()).get().await?;
    let named = mentioned(&input.body, &people);

    Ok((!named.is_empty()).then_some((subject, named)))
}

/// EP-B55: the comment is gone for good, and its thumbs-ups with it (the table's own cascade).
pub async fn remove(comment: &Comment) -> laravel::Result<()> {
    Comment::query().filter(Comment::id.eq(comment.id)).delete().await?;

    Ok(())
}

pub async fn like(user: &User, comment: &Comment) -> laravel::Result<()> {
    let liked = create!(CommentLike {
        comment_id: comment.id,
        user_id: user.id,
    })
    .await;

    // A second thumbs-up from the same member is the first one sent again.
    match liked {
        Err(error) if !db::is_unique_violation(&error) => Err(error),
        _ => Ok(()),
    }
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

    db::transaction(async |_| {
        // The write comes first: it holds the database, so two pins at once count each other.
        of(vec![comment.id]).pinned_at(laravel::now()).await?;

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

        of(pushed_out).pinned_at(None::<Timestamp>).await?;

        Ok(())
    })
    .await
}

pub async fn list(entity_type: &str, entity_id: Uuid, viewer: &User) -> laravel::Result<Vec<Posted>> {
    // Pinned comments lead, so a pin is never cut by the limit; within each group the newest is first.
    let comments = Comment::query()
        .filter(Comment::entity_type.eq(entity_type) & Comment::entity_id.eq(entity_id))
        .order_by(db::raw!("pinned_at is null"))
        .order_by(Comment::id.desc())
        .limit(100)
        .get()
        .await?;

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
            can_delete: comment.deletable_by(viewer),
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
