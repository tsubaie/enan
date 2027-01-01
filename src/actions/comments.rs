use laravel::db::{self, Condition};
use laravel::model::{Relation, create};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use schemars::JsonSchema;
use serde::Serialize;

use crate::config::workspace::Workspace;
use crate::events::CommentMentioned;
use crate::models::{
    Comment, CommentLike, CommentPolicy, Kpi, KpiPolicy, NotificationSubject, Person, PersonPolicy, Task, TaskPolicy,
    User,
};
use crate::support::json_schema::Moment;
use crate::support::notes::{MentionTarget, mentioned};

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

#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "CommentAuthor")]
pub struct Author {
    pub id: Uuid,
    pub name: String,
}

#[derive(Debug, Serialize, JsonSchema)]
#[schemars(rename = "Comment")]
pub struct Posted {
    pub id: Uuid,
    pub author: Option<Author>,
    pub body: String,
    #[schemars(with = "Moment")]
    pub created_at: Timestamp,
    pub pinned: bool,
    pub likes: u64,
    pub liked: bool,
    /// EP-B55: the reader wrote it, or is an administrator.
    pub can_delete: bool,
}

/// The record a comment sits on must exist, be of a kind that takes comments, and let this member comment.
pub async fn commentable(user: &User, kind: &str, id: Uuid) -> laravel::Result<()> {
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

/// Authorized comment creation shared by the web handler and the MCP connector (MCP-B18).
pub async fn add(user: &User, input: NewComment) -> laravel::Result<()> {
    let _ = create_comment(user, input).await?;
    Ok(())
}

/// Authorized comment creation returning the created [`Comment`] (used by Assistant proposals for Undo).
pub async fn create_comment(user: &User, input: NewComment) -> laravel::Result<Comment> {
    commentable(user, &input.entity_type, input.entity_id).await?;

    let mentions = mentions(&input.entity_type, &input.body).await?;

    let comment = create!(Comment {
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

    Ok(comment)
}

/// EP-B54: the people a comment names, read the way a note's mentions are (NOTES-B08).
async fn mentions(entity_type: &str, body: &str) -> laravel::Result<Option<(NotificationSubject, Vec<Uuid>)>> {
    let subject = match entity_type {
        "task" => NotificationSubject::Task,
        "person" => NotificationSubject::Person,
        "kpi" => NotificationSubject::Kpi,
        _ => return Ok(None),
    };
    if !body.contains('@') {
        return Ok(None);
    }

    let people = db::query!("SELECT id, full_name FROM people WHERE deleted_at IS NULL")
        .select_as::<MentionTarget>()
        .await?;
    let named = mentioned(body, &people);

    Ok((!named.is_empty()).then_some((subject, named)))
}

/// EP-B55: its writer or an administrator deletes a comment, on a record that still takes comments.
pub async fn delete(user: &User, comment: &Comment) -> laravel::Result<()> {
    commentable(user, &comment.entity_type, comment.entity_id).await?;
    user.authorize(CommentPolicy::delete, comment).await?;

    remove(comment).await
}

/// EP-B55: the comment is gone for good, and its thumbs-ups with it (the table's own cascade).
pub async fn remove(comment: &Comment) -> laravel::Result<()> {
    Comment::query().filter(Comment::id.eq(comment.id)).delete().await?;

    Ok(())
}

pub async fn like(user: &User, comment: &Comment) -> laravel::Result<()> {
    commentable(user, &comment.entity_type, comment.entity_id).await?;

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
    commentable(user, &comment.entity_type, comment.entity_id).await?;

    CommentLike::query().filter(mine(user, comment)).delete().await?;

    Ok(())
}

fn mine(user: &User, comment: &Comment) -> Condition {
    CommentLike::comment_id.eq(comment.id) & CommentLike::user_id.eq(user.id)
}

pub fn max_pinned() -> usize {
    laravel::config().section::<Workspace>().max_pinned_comments
}

pub async fn pin(user: &User, comment: &Comment, pinned: bool) -> laravel::Result<()> {
    commentable(user, &comment.entity_type, comment.entity_id).await?;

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
        .with(Comment::author)
        .with_count(Comment::likes)
        .with_exists(Comment::likes.query(|likes| likes.filter(CommentLike::user_id.eq(viewer.id))))
        .get()
        .await?;

    Ok(comments
        .into_iter()
        .map(|comment| {
            let author = comment.author.try_loaded().and_then(Option::as_ref).map(|user| Author {
                id: user.id,
                name: user.name.clone(),
            });

            Posted {
                id: comment.id,
                can_delete: comment.deletable_by(viewer),
                author,
                body: comment.body,
                created_at: comment.created_at,
                pinned: comment.pinned_at.is_some(),
                likes: comment.likes.count(),
                liked: comment.likes.exists(),
            }
        })
        .collect())
}
