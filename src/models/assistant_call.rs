use laravel::auth::{Access, policy};
use laravel::db::{Condition, Json};
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{AssistantThread, AssistantTurn, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CallSpeaker {
    User,
    Assistant,
}

/// One thing said during a call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, laravel::validation::Validate)]
pub struct CallLine {
    pub who: CallSpeaker,
    pub text: String,
}

/// What a call has used since it started, as the voice service told the browser (`ASST-C09`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, laravel::validation::Validate)]
#[serde(default)]
pub struct CallUsage {
    pub text_in: u64,
    pub text_cached: u64,
    pub audio_in: u64,
    pub audio_cached: u64,
    pub text_out: u64,
    pub audio_out: u64,
}

/// A voice call with the Assistant (`ASST-C07`). Its summary turn exists from the start, and holds its proposals.
#[model(table = "assistant_calls")]
pub struct AssistantCall {
    pub id: Uuid,
    pub user_id: Uuid,
    pub thread_id: Uuid,
    pub turn_id: Uuid,
    /// The spending set aside for the part of the call going on now.
    pub ai_run_id: Uuid,
    /// The call at the voice service. It changes when the browser connects again.
    pub provider_call_id: Option<String>,
    #[default]
    pub lines: Json<Vec<CallLine>>,
    #[default]
    pub usage: Json<CallUsage>,
    #[default]
    pub cost_micros: i64,
    /// The part of the cost that earlier runs were charged.
    #[default]
    pub settled_micros: i64,
    /// When the browser was last heard from.
    pub seen_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to(foreign_key = "thread_id")]
    pub thread: BelongsTo<AssistantThread>,
    #[belongs_to(foreign_key = "turn_id")]
    pub turn: BelongsTo<AssistantTurn>,
}

impl AssistantCall {
    pub fn live() -> Condition {
        AssistantCall::ended_at.is_null()
    }
}

/// ASST-C07: a call is its caller's alone; anyone else gets 404.
pub struct AssistantCallPolicy;

#[policy]
impl AssistantCallPolicy {
    pub fn update(user: &User, call: &AssistantCall) -> Access {
        if call.user_id == user.id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}
