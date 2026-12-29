use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;
use serde_json::{Value, to_value};

use crate::actions::{committees, kpis, notes, objectives, people, tasks};
use crate::models::{
    Committee, CommitteeDecision, CommitteePolicy, KpiPolicy, NotePolicy, PersonPolicy, TaskPolicy, User,
};

/// Lookup lists required by each native entity detail component (`KpiDetail`, `TaskDetail`, etc.)
/// when opened as a slide-over right over the assistant chat (`ASST-B07`).
#[derive(Serialize, Default)]
pub struct PanelContext {
    pub assignees: Vec<people::Assignee>,
    pub objectives: Vec<objectives::ObjectiveOption>,
    pub committees: Vec<committees::CommitteeChoice>,
    pub note_people: Vec<people::Assignee>,
    pub tags: Vec<String>,
    pub mentionable: Vec<people::Assignee>,
}

/// Maps an incoming citation/panel entity type onto the native Enan module detail component that renders it.
pub fn canonical_type(entity_type: Option<&str>) -> Option<&'static str> {
    match entity_type? {
        "kpi" => Some("kpi"),
        "task" => Some("task"),
        "note" => Some("note"),
        "committee" | "decision" => Some("committee"),
        "person" => Some("person"),
        _ => None,
    }
}

/// ASST-B07: load the real native module detail record (`KpiDetail`, `TaskDetail`, `NoteDetail`,
/// `CommitteeDetail`, `PersonDetail`) for the slide-over panel opened right over the assistant chat.
/// Enforces module policies and viewer visibility; returns `Ok(None)` when inaccessible.
pub async fn open_detail(user: &User, entity_type: Option<&str>, id: Option<Uuid>) -> laravel::Result<Option<Value>> {
    let (Some(entity_type), Some(id)) = (entity_type, id) else {
        return Ok(None);
    };

    match entity_type {
        "kpi" => {
            if !user.can(KpiPolicy::view_any, ()).await? {
                return Ok(None);
            }
            let record = kpis::open_record(user, Some(id)).await?;
            Ok(record.map(to_value).transpose()?)
        }
        "task" => {
            if !user.can(TaskPolicy::view_any, ()).await? {
                return Ok(None);
            }
            let record = tasks::open_record(user, Some(id)).await?;
            Ok(record.map(to_value).transpose()?)
        }
        "note" => {
            if !user.can(NotePolicy::view_any, ()).await? {
                return Ok(None);
            }
            let record = notes::open_record(user, Some(id)).await?;
            Ok(record.map(to_value).transpose()?)
        }
        "committee" => {
            if !user.can(CommitteePolicy::view_any, ()).await? {
                return Ok(None);
            }
            let record = committees::open_record(user, Some(id)).await?;
            Ok(record.map(to_value).transpose()?)
        }
        "decision" => {
            if !user.can(CommitteePolicy::view_any, ()).await? {
                return Ok(None);
            }
            let viewer = user.viewer_scope().await?;
            let visible_committee = match Committee::visible_to(viewer) {
                Some(scope) => Committee::live() & scope,
                None => Committee::live(),
            };
            let Some(decision) = CommitteeDecision::query()
                .filter(CommitteeDecision::id.eq(id) & CommitteeDecision::live())
                .filter(CommitteeDecision::committee.exists_where(visible_committee))
                .first()
                .await?
            else {
                return Ok(None);
            };
            let record = committees::open_record(user, Some(decision.committee_id)).await?;
            Ok(record.map(to_value).transpose()?)
        }
        "person" => {
            if !user.can(PersonPolicy::view_any, ()).await? {
                return Ok(None);
            }
            let record = people::open_record(user, Some(id)).await?;
            Ok(record.map(to_value).transpose()?)
        }
        _ => Ok(None),
    }
}

/// Loads only the picker/lookup data required by the currently opened native entity detail panel.
pub async fn load_context(user: &User, entity_type: Option<&str>) -> laravel::Result<Option<PanelContext>> {
    let Some(kind) = canonical_type(entity_type) else {
        return Ok(None);
    };
    let viewer = user.viewer_scope().await?;
    let mut ctx = PanelContext::default();

    match kind {
        "kpi" => {
            ctx.assignees = people::assignable().await?;
            ctx.objectives = objectives::options().await?;
            ctx.mentionable = people::directory().await?;
        }
        "task" => {
            ctx.assignees = people::assignable().await?;
            ctx.committees = committees::choices(None, viewer).await?;
            ctx.mentionable = people::directory().await?;
        }
        "note" => {
            ctx.tags = notes::tags(viewer).await?.into_iter().map(|t| t.tag).collect();
            ctx.note_people = people::directory().await?;
            ctx.committees = committees::choices(None, viewer).await?;
        }
        "committee" => {}
        "person" => {
            ctx.tags = people::tags().await?.into_iter().map(|t| t.tag).collect();
            ctx.mentionable = people::directory().await?;
        }
        _ => return Ok(None),
    }

    Ok(Some(ctx))
}
