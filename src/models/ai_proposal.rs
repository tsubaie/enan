use laravel::auth::{Access, policy};
use laravel::db::{Condition, Json};
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::models::User;

/// AI-B07, AI-B08, AI-B09: what kind of domain mutation a pending AI proposal represents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProposalKind {
    CreateTask,
    CreateCommitteeDecision,
    NoteTags,
    CreateNote,
    CreateKpiReading,
    CreateComment,
}

/// Lifecycle state of an editable AI proposal (`AI-B08`, `AI-B09`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    Pending,
    Approved,
    Dismissed,
    Superseded,
    Expired,
}

/// An existing visible record that closely matches a proposed task or decision (`#187 Stage 5`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalWarningMatch {
    pub entity_type: String,
    pub id: Uuid,
    /// Never stored: filled in from the live record, so a deleted or hidden one leaves no title behind.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub committee_id: Option<Uuid>,
}

impl ProposalWarningMatch {
    pub fn task(id: Uuid, title: String) -> Self {
        Self {
            entity_type: "task".to_owned(),
            id,
            title,
            committee_id: None,
        }
    }

    pub fn decision(id: Uuid, committee_id: Uuid, reference_code: &str, title: &str) -> Self {
        Self {
            entity_type: "committee_decision".to_owned(),
            id,
            title: format!("{reference_code} · {title}"),
            committee_id: Some(committee_id),
        }
    }
}

/// Structured disambiguation or guardrail chip attached to a proposal (`AI-B07`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalWarning {
    pub code: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub matches: Vec<ProposalWarningMatch>,
}

impl ProposalWarning {
    pub fn code(code: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            candidates: Vec::new(),
            matches: Vec::new(),
        }
    }

    pub fn with_candidates(code: impl Into<String>, candidates: Vec<String>) -> Self {
        Self {
            code: code.into(),
            candidates,
            matches: Vec::new(),
        }
    }

    pub fn with_matches(code: impl Into<String>, matches: Vec<ProposalWarningMatch>) -> Self {
        Self {
            code: code.into(),
            candidates: Vec::new(),
            matches,
        }
    }
}

/// AI-B07, AI-B08, AI-B09: a private, reviewable AI suggestion bound to a run and generation.
/// Never auto-commits; stores the resulting record ID upon approval for idempotent replays.
#[model(table = "ai_proposals")]
pub struct AiProposal {
    pub id: Uuid,
    pub run_id: Uuid,
    pub owner_id: Uuid,
    pub source_type: String,
    pub source_id: Uuid,
    pub source_revision: Option<i64>,
    #[default]
    pub generation: i32,
    pub kind: ProposalKind,
    pub status: ProposalStatus,
    #[default]
    pub position: i32,
    pub depends_on_id: Option<Uuid>,
    pub payload: Json<Value>,
    pub source_quote: Option<String>,
    #[default]
    pub warnings: Json<Vec<ProposalWarning>>,
    pub result_entity_type: Option<String>,
    pub result_entity_id: Option<Uuid>,
    pub expires_at: Option<Timestamp>,
    pub committed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl AiProposal {
    pub const SOURCE_NOTE: &str = "note";
    pub const SOURCE_VOICE_CAPTURE: &str = "voice_capture";

    pub fn pending() -> Condition {
        AiProposal::status.eq(ProposalStatus::Pending)
    }

    pub fn for_source(owner_id: Uuid, source_type: &'static str, source_id: Uuid) -> Condition {
        AiProposal::owner_id.eq(owner_id)
            & AiProposal::source_type.eq(source_type)
            & AiProposal::source_id.eq(source_id)
    }

    pub fn is_expired(&self, now: Timestamp) -> bool {
        self.expires_at.is_some_and(|at| at <= now)
    }
}

pub struct AiProposalPolicy;

#[policy]
impl AiProposalPolicy {
    pub fn view(user: &User, proposal: &AiProposal) -> Access {
        if proposal.owner_id == user.id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn update(user: &User, proposal: &AiProposal) -> Access {
        Self::view(user, proposal)
    }
}

#[factory(AiProposal)]
pub struct AiProposalFactory;

impl AiProposalFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<AiProposal> {
        create!(AiProposal {
            run_id: laravel::str::uuid7(),
            owner_id: laravel::str::uuid7(),
            source_type: AiProposal::SOURCE_NOTE.to_owned(),
            source_id: laravel::str::uuid7(),
            kind: ProposalKind::CreateTask,
            status: ProposalStatus::Pending,
            payload: Json(json!({ "title": fake.sentence() })),
        })
    }

    pub fn approved(self, entity_type: &'static str, entity_id: Uuid) -> Self {
        self.state(move |proposal, _| {
            proposal
                .status(ProposalStatus::Approved)
                .result_entity_type(entity_type)
                .result_entity_id(entity_id)
                .committed_at(laravel::now())
        })
    }

    pub fn dismissed(self) -> Self {
        self.state(|proposal, _| proposal.status(ProposalStatus::Dismissed))
    }

    pub fn superseded(self) -> Self {
        self.state(|proposal, _| proposal.status(ProposalStatus::Superseded))
    }
}
