use laravel::auth::{Access, policy};
use laravel::db::{Condition, Json};
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::{AssistantThread, AssistantTurn, User};

/// ASST-W01: the 8 safe write actions the Executive Assistant may propose (zero deletes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AssistantProposalKind {
    CreateTask,
    UpdateTask,
    CompleteTask,
    ReopenTask,
    DraftNote,
    UpdateNote,
    AddKpiReading,
    AddComment,
}

impl AssistantProposalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CreateTask => "create_task",
            Self::UpdateTask => "update_task",
            Self::CompleteTask => "complete_task",
            Self::ReopenTask => "reopen_task",
            Self::DraftNote => "draft_note",
            Self::UpdateNote => "update_note",
            Self::AddKpiReading => "add_kpi_reading",
            Self::AddComment => "add_comment",
        }
    }
}

/// Lifecycle state of one server-stored Action Proposal Card (`ASST-W02`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum AssistantProposalStatus {
    Pending,
    Applied,
    Discarded,
    Undone,
    Failed,
    Stale,
}

/// Candidate owner or record returned inside an ambiguity / duplicate warning (`ASST-W03`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalCandidate {
    pub id: Uuid,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
}

/// Reference to an existing record that may duplicate a proposed write (`ASST-W03`).
/// Stored with opaque ID only; `title` is re-resolved live on read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalDuplicateRef {
    pub entity_type: String,
    pub id: Uuid,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
}

/// Structured warning/guardrail chip on an [`AssistantProposal`] (`ASST-W03`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssistantProposalWarning {
    /// `ambiguous_owner` | `resolved_date` | `possible_duplicate` | `missing_required` | `duplicate_reading_date`
    pub code: String,
    /// Blocking warnings keep Apply disabled until resolved in the card.
    #[serde(default)]
    pub blocking: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_text: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<ProposalCandidate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub duplicates: Vec<ProposalDuplicateRef>,
}

/// Server-stored write proposal bound to one user, thread, and turn (`ASST-W01`..`ASST-W07`).
#[model(table = "assistant_proposals")]
pub struct AssistantProposal {
    pub id: Uuid,
    pub user_id: Uuid,
    pub thread_id: Uuid,
    pub turn_id: Uuid,
    pub kind: AssistantProposalKind,
    #[default]
    pub status: AssistantProposalStatus,
    #[default]
    pub position: i32,
    pub target_entity_type: Option<String>,
    pub target_entity_id: Option<Uuid>,
    pub expected_revision: Option<i64>,
    #[default]
    pub before_snapshot: Json<Value>,
    #[default]
    pub payload: Json<Value>,
    #[default]
    pub warnings: Json<Vec<AssistantProposalWarning>>,
    pub result_entity_type: Option<String>,
    pub result_entity_id: Option<Uuid>,
    #[default]
    pub undo_data: Json<Value>,
    pub error_code: Option<String>,
    pub applied_at: Option<Timestamp>,
    pub undone_at: Option<Timestamp>,
    pub discarded_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to(foreign_key = "thread_id")]
    pub thread: BelongsTo<AssistantThread>,
    #[belongs_to(foreign_key = "turn_id")]
    pub turn: BelongsTo<AssistantTurn>,
}

impl AssistantProposal {
    pub fn owned_by(user_id: Uuid) -> Condition {
        AssistantProposal::user_id.eq(user_id)
    }

    pub fn pending() -> Condition {
        AssistantProposal::status.eq(AssistantProposalStatus::Pending)
    }
}

/// ASST-W04: proposals are strictly private to their owner; cross-user access returns 404.
pub struct AssistantProposalPolicy;

#[policy]
impl AssistantProposalPolicy {
    pub fn view(user: &User, proposal: &AssistantProposal) -> Access {
        if proposal.user_id == user.id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn update(user: &User, proposal: &AssistantProposal) -> Access {
        Self::view(user, proposal)
    }
}

#[factory(AssistantProposal)]
pub struct AssistantProposalFactory;

impl AssistantProposalFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AssistantProposal> {
        create!(AssistantProposal {
            user_id: laravel::str::uuid7(),
            thread_id: laravel::str::uuid7(),
            turn_id: laravel::str::uuid7(),
            kind: AssistantProposalKind::CreateTask,
            status: AssistantProposalStatus::Pending,
            payload: Json(json!({ "title": fake.sentence() })),
        })
    }
}
