use laravel::auth::{Access, policy};
use laravel::db::{Condition, Json};
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::User;

/// Role of one turn in an Executive Assistant conversation thread (`ASST-B01`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AssistantTurnRole {
    User,
    Assistant,
    CallSummary,
}

/// Completion state of one Assistant turn (`ASST-B04`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AssistantTurnStatus {
    Completed,
    Stopped,
    Failed,
}

/// One cited workspace record. Only opaque identifiers are stored; `title` is resolved live for the
/// viewing user so deleted or hidden records never leak across permission changes (`ASST-B02`, `ASST-B07`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantCitationRef {
    pub entity_type: String,
    pub id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committee_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
}

impl AssistantCitationRef {
    pub fn stored(entity_type: impl Into<String>, id: Uuid, committee_id: Option<Uuid>) -> Self {
        Self {
            entity_type: entity_type.into(),
            id,
            committee_id,
            title: String::new(),
        }
    }
}

/// One plain-language read tool step shown inside the collapsed tool activity pill (`ASST-B06`).
/// Never stores raw JSON payloads or cached titles.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolActivityStep {
    /// Capability area key translated on the client (e.g., `tasks`, `committees`, `search`, `kpis`, ...).
    pub area: String,
    /// Number of visible records touched in this step.
    #[serde(default)]
    pub source_count: u32,
    /// Records consulted in this step (titles hydrated live on read).
    #[serde(default)]
    pub records: Vec<AssistantCitationRef>,
}

/// A private Executive Assistant conversation thread owned by one member (`ASST-B01`).
#[model(table = "assistant_threads")]
pub struct AssistantThread {
    pub id: Uuid,
    pub user_id: Uuid,
    pub conversation_id: Option<String>,
    #[default]
    pub title: String,
    pub context_entity_type: Option<String>,
    pub context_entity_id: Option<Uuid>,
    pub archived_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
    pub last_activity_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many(foreign_key = "thread_id")]
    pub turns: HasMany<AssistantTurn>,
}

impl AssistantThread {
    pub fn owned_by(user_id: Uuid) -> Condition {
        AssistantThread::user_id.eq(user_id)
    }

    pub fn live() -> Condition {
        AssistantThread::deleted_at.is_null()
    }

    pub fn trashed() -> Condition {
        AssistantThread::deleted_at.is_not_null()
    }

    pub fn active() -> Condition {
        AssistantThread::deleted_at.is_null() & AssistantThread::archived_at.is_null()
    }

    pub fn archived() -> Condition {
        AssistantThread::deleted_at.is_null() & AssistantThread::archived_at.is_not_null()
    }
}

/// One ordered message or card turn inside an [`AssistantThread`] (`ASST-B01`).
#[model(table = "assistant_turns")]
pub struct AssistantTurn {
    pub id: Uuid,
    pub thread_id: Uuid,
    pub role: AssistantTurnRole,
    #[default]
    pub content: String,
    #[default]
    pub status: AssistantTurnStatus,
    #[default]
    pub tool_activity: Json<Vec<ToolActivityStep>>,
    #[default]
    pub citations: Json<Vec<AssistantCitationRef>>,
    #[default]
    pub meta: Json<Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to(foreign_key = "thread_id")]
    pub thread: BelongsTo<AssistantThread>,
}

/// ASST-B01: threads are strictly private to their owner; cross-user access returns 404.
pub struct AssistantThreadPolicy;

#[policy]
impl AssistantThreadPolicy {
    pub fn view(user: &User, thread: &AssistantThread) -> Access {
        if thread.user_id == user.id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn update(user: &User, thread: &AssistantThread) -> Access {
        Self::view(user, thread)
    }

    pub fn delete(user: &User, thread: &AssistantThread) -> Access {
        Self::view(user, thread)
    }
}

#[factory(AssistantThread)]
pub struct AssistantThreadFactory;

impl AssistantThreadFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AssistantThread> {
        create!(AssistantThread {
            user_id: laravel::str::uuid7(),
            title: fake.sentence(),
            last_activity_at: laravel::now(),
        })
    }

    pub fn archived(self) -> Self {
        self.state(|thread, _| thread.archived_at(laravel::now()))
    }
}

#[factory(AssistantTurn)]
pub struct AssistantTurnFactory;

impl AssistantTurnFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AssistantTurn> {
        create!(AssistantTurn {
            thread_id: laravel::str::uuid7(),
            role: AssistantTurnRole::User,
            content: fake.sentence(),
            status: AssistantTurnStatus::Completed,
            tool_activity: Json(Vec::new()),
            citations: Json(Vec::new()),
            meta: Json(json!({})),
        })
    }
}
