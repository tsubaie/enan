use laravel::auth::policy;
use laravel::model::{BelongsTo, HasMany, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::models::User;

#[model]
pub struct Comment {
    pub id: Uuid,
    pub entity_type: String,
    pub entity_id: Uuid,
    pub body: String,
    pub created_by: Option<Uuid>,
    pub pinned_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "created_by")]
    pub author: BelongsTo<Option<User>>,
    #[has_many]
    pub likes: HasMany<CommentLike>,
}

impl Comment {
    /// EP-B55: a comment is deleted by whoever wrote it, or by an administrator.
    pub fn deletable_by(&self, user: &User) -> bool {
        user.is_admin() || self.created_by == Some(user.id)
    }
}

pub struct CommentPolicy;

#[policy]
impl CommentPolicy {
    pub fn delete(user: &User, comment: &Comment) -> bool {
        comment.deletable_by(user)
    }
}

#[model]
pub struct CommentLike {
    pub id: Uuid,
    pub comment_id: Uuid,
    pub user_id: Uuid,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
