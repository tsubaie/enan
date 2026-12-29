use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use laravel::ai::{Agent, Event as AiEvent, Message as AiMessage};
use laravel::db::Json as DbJson;
use laravel::http::Json as HttpJson;
use laravel::http::sse::{Event as SseEvent, EventStream};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::stream::StreamExt;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::json;

use crate::actions::assistant_proposals::{self, AssistantProposalView};
use crate::actions::{ai_settings, committees, kpis, notes, objectives, people, settings, tasks};
use crate::ai::agents::{AssistantContext, ExecutiveAssistantAgent};
use crate::ai::budget::{self, BudgetRefusal, ReservationRequest, Settlement};
use crate::ai::capabilities;
use crate::ai::providers::{self, PolicyRefusal};
use crate::ai::tools::assistant::{SharedCollector, ToolRunCollector};
use crate::models::{
    AiModality, AssistantCitationRef, AssistantThread, AssistantThreadPolicy, AssistantTurn, AssistantTurnRole,
    AssistantTurnStatus, Committee, CommitteeDecision, CommitteePolicy, CommitteeStatus, DecisionStatus, Direction,
    Kpi, KpiPolicy, Note, NotePolicy, Person, PersonPolicy, Task, TaskPolicy, TaskPriority, TaskStatus,
    ToolActivityStep, Unit, User, ViewerScope,
};
use crate::support::kpis::Status as KpiStatus;
use crate::support::locale::Locale;
use crate::support::tasks::{timezone, today};

const ASSISTANT_CHAT_CAPABILITY: &str = "assistant_chat";
const MAX_CHAT_INPUT_TOKENS_RESERVE: u64 = 32_000;
const MAX_CHAT_OUTPUT_TOKENS_RESERVE: u64 = 4_096;
const MAX_TITLE_CHARS: usize = 80;

pub const VALID_CONTEXT_TYPES: &[&str] = &["task", "note", "committee", "kpi", "person"];

#[derive(Debug, Clone, Serialize)]
pub struct ContextPillView {
    pub entity_type: String,
    pub id: Uuid,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThreadSummary {
    pub id: Uuid,
    pub title: String,
    pub context: Option<ContextPillView>,
    pub archived_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
    pub last_activity_at: Timestamp,
    pub created_at: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

/// Scannable visual glance card hydrated live from a cited record (`ASST-B07`).
/// Never persisted in the database so live values and per-user visibility stay authoritative.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VisualCard {
    Kpi {
        id: Uuid,
        title: String,
        category: Option<String>,
        unit: Unit,
        direction: Direction,
        status: KpiStatus,
        value: Option<f64>,
        current: Option<f64>,
        current_date: Option<String>,
        target: Option<f64>,
        achievement: Option<f64>,
        percent_change: Option<f64>,
        owner: Option<String>,
        trend: Vec<f64>,
    },
    Task {
        id: Uuid,
        title: String,
        status: TaskStatus,
        priority: Option<TaskPriority>,
        due_date: Option<String>,
        overdue: bool,
        owner: Option<String>,
        committee: Option<String>,
    },
    Committee {
        id: Uuid,
        title: String,
        status: CommitteeStatus,
        open_tasks: u64,
        overdue_tasks: u64,
        completed_tasks: u64,
        pending_decisions: u64,
    },
    Person {
        id: Uuid,
        title: String,
        role_title: Option<String>,
        organization: Option<String>,
        email: Option<String>,
        color_hue: Option<i64>,
        initials: Option<String>,
        open_tasks: u64,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct TurnView {
    pub id: Uuid,
    pub role: AssistantTurnRole,
    pub content: String,
    pub status: AssistantTurnStatus,
    pub tool_activity: Vec<ToolActivityStep>,
    pub citations: Vec<AssistantCitationRef>,
    pub visuals: Vec<VisualCard>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proposals: Vec<AssistantProposalView>,
    pub created_at: Timestamp,
}

/// Prior turn sent in-memory for an ephemeral temporary chat (never persisted to the database).
#[laravel::input]
#[derive(Clone)]
pub struct TemporaryHistoryMessage {
    #[validate(required, max_length(16))]
    pub role: String,
    #[validate(required, max_length(8000))]
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThreadDetail {
    pub id: Uuid,
    pub title: String,
    pub context: Option<ContextPillView>,
    pub archived_at: Option<Timestamp>,
    pub deleted_at: Option<Timestamp>,
    pub last_activity_at: Timestamp,
    pub created_at: Timestamp,
    pub turns: Vec<TurnView>,
}

/// Lookup lists required by each native entity detail component (`KpiDetail`, `TaskDetail`, etc.)
/// when opened as a slide-over right over the assistant chat (`ASST-B07`).
#[derive(Serialize, Default)]
pub struct AssistantPanelContext {
    pub assignees: Vec<people::Assignee>,
    pub objectives: Vec<objectives::ObjectiveOption>,
    pub committees: Vec<committees::CommitteeChoice>,
    pub note_people: Vec<people::Assignee>,
    pub tags: Vec<String>,
    pub mentionable: Vec<people::Assignee>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssistantError {
    Disabled,
    BudgetReached,
    NotConfigured,
    DestinationBlocked(&'static str),
}

impl AssistantError {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Disabled => "assistant_disabled",
            Self::BudgetReached => "assistant_budget_reached",
            Self::NotConfigured => "not_configured",
            Self::DestinationBlocked(reason) => reason,
        }
    }
}

/// ASST-B03: Assistant Text Chat is available only when global AI is on, member is allowed, and chat toggle is on.
pub async fn chat_enabled_for(user: &User) -> laravel::Result<bool> {
    if !ai_settings::enabled().await? || !providers::allows(user).await? {
        return Ok(false);
    }

    Ok(settings::get("ai.assistant_chat_enabled")
        .await?
        .as_bool()
        .unwrap_or(false))
}

/// ASST-B03: Assistant Live Voice Calls are gated independently of Text Chat.
pub async fn voice_enabled_for(user: &User) -> laravel::Result<bool> {
    if !ai_settings::enabled().await? || !providers::allows(user).await? {
        return Ok(false);
    }

    Ok(settings::get("ai.assistant_voice_enabled")
        .await?
        .as_bool()
        .unwrap_or(false))
}

/// ASST-B01: list live (non-trashed) threads owned by `user`, ordered by recent activity.
pub async fn list_threads(user: &User, include_archived: bool) -> laravel::Result<Vec<ThreadSummary>> {
    let viewer = user.viewer_scope().await?;
    let mut query = AssistantThread::query()
        .filter(AssistantThread::owned_by(user.id))
        .filter(AssistantThread::live());
    if !include_archived {
        query = query.filter(AssistantThread::active());
    }

    let threads = query
        .order_by(AssistantThread::last_activity_at.desc())
        .order_by(AssistantThread::id.desc())
        .limit(100)
        .get()
        .await?;

    hydrate_thread_summaries(viewer, threads).await
}

/// ASST-B01: list trashed threads owned by `user`, ordered most recently trashed first.
pub async fn list_trashed_threads(user: &User) -> laravel::Result<Vec<ThreadSummary>> {
    let viewer = user.viewer_scope().await?;
    let threads = AssistantThread::query()
        .filter(AssistantThread::owned_by(user.id))
        .filter(AssistantThread::trashed())
        .order_by(AssistantThread::deleted_at.desc())
        .order_by(AssistantThread::id.desc())
        .limit(100)
        .get()
        .await?;

    hydrate_thread_summaries(viewer, threads).await
}

/// ASST-B01: search a member's own live threads (active & archived) by title or turn content.
pub async fn search_threads(user: &User, raw_query: &str) -> laravel::Result<Vec<ThreadSummary>> {
    let trimmed = raw_query.trim();
    if trimmed.is_empty() {
        return list_threads(user, true).await;
    }

    #[derive(laravel::db::FromRow)]
    struct ThreadSearchMatch {
        id: Uuid,
        matched_content: Option<String>,
    }

    let escaped = trimmed.replace('!', "!!").replace('%', "!%").replace('_', "!_");
    let pattern = format!("%{escaped}%");
    let user_id = user.id;

    let matches: Vec<ThreadSearchMatch> = laravel::db::query!(
        r#"
        SELECT
            at.id,
            (
                SELECT t.content
                FROM assistant_turns t
                WHERE t.thread_id = at.id AND t.content ILIKE {pattern} ESCAPE '!'
                ORDER BY t.created_at DESC
                LIMIT 1
            ) AS matched_content
        FROM assistant_threads at
        WHERE at.user_id = {user_id}
          AND at.deleted_at IS NULL
          AND (
              at.title ILIKE {pattern} ESCAPE '!'
              OR EXISTS (
                  SELECT 1 FROM assistant_turns t
                  WHERE t.thread_id = at.id AND t.content ILIKE {pattern} ESCAPE '!'
              )
          )
        ORDER BY at.last_activity_at DESC, at.id DESC
        LIMIT 50
        "#
    )
    .select_as::<ThreadSearchMatch>()
    .await?;

    if matches.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<Uuid> = matches.iter().map(|m| m.id).collect();
    let snippet_by_id: HashMap<Uuid, String> = matches
        .into_iter()
        .filter_map(|m| {
            let content = m.matched_content?;
            build_search_snippet(&content, trimmed).map(|s| (m.id, s))
        })
        .collect();

    let viewer = user.viewer_scope().await?;
    let threads = AssistantThread::query()
        .filter(AssistantThread::owned_by(user.id))
        .filter(AssistantThread::live())
        .filter(AssistantThread::id.is_in(ids))
        .order_by(AssistantThread::last_activity_at.desc())
        .order_by(AssistantThread::id.desc())
        .get()
        .await?;

    let mut summaries = hydrate_thread_summaries(viewer, threads).await?;
    for summary in &mut summaries {
        summary.snippet = snippet_by_id.get(&summary.id).cloned();
    }

    Ok(summaries)
}

fn build_search_snippet(content: &str, needle: &str) -> Option<String> {
    // Strip internal `[[cite:...]]` markers so raw tokens never appear in search previews.
    let mut cleaned = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(start) = rest.find("[[cite:") {
        cleaned.push_str(&rest[..start]);
        let after = &rest[start + 7..];
        let Some(end) = after.find("]]") else {
            break;
        };
        rest = &after[end + 2..];
    }
    cleaned.push_str(rest);

    let collapsed: String = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return None;
    }

    let chars: Vec<char> = collapsed.chars().collect();
    let lower_haystack: String = chars.iter().flat_map(|c| c.to_lowercase()).collect();
    let lower_needle = needle.to_lowercase();
    let match_char_idx = lower_haystack
        .find(&lower_needle)
        .map(|byte_idx| lower_haystack[..byte_idx].chars().count())
        .unwrap_or(0)
        .min(chars.len());

    let start = match_char_idx.saturating_sub(28);
    let end = (start + 96).min(chars.len());
    let mut excerpt: String = chars[start..end].iter().collect();
    if start > 0 {
        excerpt = format!("…{}", excerpt.trim_start());
    }
    if end < chars.len() {
        excerpt = format!("{}…", excerpt.trim_end());
    }
    Some(excerpt)
}

async fn hydrate_thread_summaries(
    viewer: Option<ViewerScope>,
    threads: Vec<AssistantThread>,
) -> laravel::Result<Vec<ThreadSummary>> {
    let context_refs: Vec<AssistantCitationRef> = threads
        .iter()
        .filter_map(|t| {
            Some(AssistantCitationRef::stored(
                t.context_entity_type.as_deref()?,
                t.context_entity_id?,
                None,
            ))
        })
        .collect();
    let titles = resolve_live_titles(viewer, &context_refs).await?;

    Ok(threads
        .into_iter()
        .map(|thread| {
            let context =
                resolve_context_from_map(thread.context_entity_type.as_deref(), thread.context_entity_id, &titles);
            ThreadSummary {
                id: thread.id,
                title: thread.title,
                context,
                archived_at: thread.archived_at,
                deleted_at: thread.deleted_at,
                last_activity_at: thread.last_activity_at,
                created_at: thread.created_at,
                snippet: None,
            }
        })
        .collect())
}

/// ASST-B01: create a new private Assistant thread, validating context record visibility if given.
pub async fn create_thread(
    user: &User,
    context_entity_type: Option<&str>,
    context_entity_id: Option<Uuid>,
) -> laravel::Result<ThreadSummary> {
    let viewer = user.viewer_scope().await?;
    let (ctx_type, ctx_id, context) = resolve_requested_context(viewer, context_entity_type, context_entity_id).await?;
    let now = laravel::now();

    let thread = create!(AssistantThread {
        user_id: user.id,
        conversation_id: None,
        title: String::new(),
        context_entity_type: ctx_type,
        context_entity_id: ctx_id,
        archived_at: None,
        deleted_at: None,
        last_activity_at: now,
    })
    .await?;

    Ok(ThreadSummary {
        id: thread.id,
        title: thread.title,
        context,
        archived_at: thread.archived_at,
        deleted_at: thread.deleted_at,
        last_activity_at: thread.last_activity_at,
        created_at: thread.created_at,
        snippet: None,
    })
}

/// ASST-B01, ASST-B02: load one private thread and hydrate its citations/context strictly for `user`.
pub async fn open_thread(user: &User, thread: &AssistantThread) -> laravel::Result<ThreadDetail> {
    user.authorize(AssistantThreadPolicy::view, thread).await?;
    let viewer = user.viewer_scope().await?;

    let turns = AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id))
        .order_by(AssistantTurn::created_at.asc())
        .order_by(AssistantTurn::id.asc())
        .limit(200)
        .get()
        .await?;

    let mut all_refs = Vec::new();
    if let (Some(kind), Some(id)) = (thread.context_entity_type.as_deref(), thread.context_entity_id) {
        all_refs.push(AssistantCitationRef::stored(kind, id, None));
    }
    for turn in &turns {
        all_refs.extend(turn.citations.0.iter().cloned());
        for step in &turn.tool_activity.0 {
            all_refs.extend(step.records.iter().cloned());
        }
    }

    let titles = resolve_live_titles(viewer, &all_refs).await?;
    let context = resolve_context_from_map(thread.context_entity_type.as_deref(), thread.context_entity_id, &titles);

    let turn_ids: Vec<Uuid> = turns.iter().map(|t| t.id).collect();
    let mut proposals_by_turn = assistant_proposals::load_proposals_by_turn(user, &turn_ids).await?;

    let mut turn_views = Vec::with_capacity(turns.len());
    for turn in turns {
        let mut view = hydrate_turn(turn, &titles);
        if view.role == AssistantTurnRole::Assistant {
            if !view.citations.is_empty() {
                view.visuals = build_visual_cards(user, &view.citations).await?;
            }
            if let Some(proposals) = proposals_by_turn.remove(&view.id) {
                view.proposals = proposals;
            }
        }
        turn_views.push(view);
    }

    Ok(ThreadDetail {
        id: thread.id,
        title: thread.title.clone(),
        context,
        archived_at: thread.archived_at,
        deleted_at: thread.deleted_at,
        last_activity_at: thread.last_activity_at,
        created_at: thread.created_at,
        turns: turn_views,
    })
}

/// ASST-B01: rename a thread or update/dismiss its context pill.
pub async fn update_thread(
    user: &User,
    mut thread: AssistantThread,
    title: Option<String>,
    clear_context: bool,
    context_entity_type: Option<&str>,
    context_entity_id: Option<Uuid>,
) -> laravel::Result<ThreadSummary> {
    user.authorize(AssistantThreadPolicy::update, &thread).await?;
    let viewer = user.viewer_scope().await?;

    let next_title = match title {
        Some(raw) => raw.trim().chars().take(MAX_TITLE_CHARS).collect::<String>(),
        None => thread.title.clone(),
    };

    let (next_ctx_type, next_ctx_id, context) = if clear_context {
        (None, None, None)
    } else if context_entity_type.is_some() || context_entity_id.is_some() {
        resolve_requested_context(viewer, context_entity_type, context_entity_id).await?
    } else {
        let current = match (thread.context_entity_type.as_deref(), thread.context_entity_id) {
            (Some(kind), Some(id)) => {
                let titles = resolve_live_titles(viewer, &[AssistantCitationRef::stored(kind, id, None)]).await?;
                resolve_context_from_map(Some(kind), Some(id), &titles)
            }
            _ => None,
        };
        (thread.context_entity_type.clone(), thread.context_entity_id, current)
    };

    update!(thread {
        title: next_title,
        context_entity_type: next_ctx_type,
        context_entity_id: next_ctx_id,
    })
    .await?;

    Ok(ThreadSummary {
        id: thread.id,
        title: thread.title,
        context,
        archived_at: thread.archived_at,
        deleted_at: thread.deleted_at,
        last_activity_at: thread.last_activity_at,
        created_at: thread.created_at,
        snippet: None,
    })
}

/// ASST-B01: archive or unarchive a thread owned by `user`.
pub async fn set_archived(
    user: &User,
    mut thread: AssistantThread,
    archived: bool,
) -> laravel::Result<AssistantThread> {
    user.authorize(AssistantThreadPolicy::update, &thread).await?;

    let archived_at: Option<Timestamp> = archived.then(|| laravel::now().into());
    update!(thread { archived_at }).await?;

    Ok(thread)
}

/// ASST-B01: move a private Assistant thread to Trash (soft-delete, undoable).
pub async fn trash_thread(user: &User, mut thread: AssistantThread) -> laravel::Result<AssistantThread> {
    user.authorize(AssistantThreadPolicy::delete, &thread).await?;

    let deleted_at: Option<Timestamp> = Some(laravel::now().into());
    update!(thread { deleted_at }).await?;

    Ok(thread)
}

/// ASST-B01: restore a trashed Assistant thread owned by `user`.
pub async fn restore_thread(user: &User, mut thread: AssistantThread) -> laravel::Result<ThreadSummary> {
    user.authorize(AssistantThreadPolicy::delete, &thread).await?;

    update!(thread { deleted_at: None }).await?;

    let viewer = user.viewer_scope().await?;
    let mut summaries = hydrate_thread_summaries(viewer, vec![thread]).await?;
    Ok(summaries.pop().expect("restored thread summary"))
}

/// ASST-B01: permanently delete a trashed Assistant thread and its underlying AI conversation history.
pub async fn force_delete_thread(user: &User, thread: AssistantThread) -> laravel::Result<()> {
    user.authorize(AssistantThreadPolicy::delete, &thread).await?;

    if let Some(conv_id) = thread.conversation_id.as_deref() {
        let _ = laravel::db::query!("DELETE FROM agent_conversations WHERE id = {conv_id}")
            .delete()
            .await;
    }

    thread.delete().await?;
    Ok(())
}

/// Maps an incoming citation/panel entity type onto the native Enan module detail component that renders it.
pub fn canonical_panel_type(entity_type: Option<&str>) -> Option<&'static str> {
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
pub async fn open_panel_detail(
    user: &User,
    entity_type: Option<&str>,
    id: Option<Uuid>,
) -> laravel::Result<Option<serde_json::Value>> {
    let (Some(entity_type), Some(id)) = (entity_type, id) else {
        return Ok(None);
    };

    match entity_type {
        "kpi" => {
            if !user.can(KpiPolicy::view_any, ()).await? {
                return Ok(None);
            }
            let record = kpis::open_record(user, Some(id)).await?;
            Ok(record.map(serde_json::to_value).transpose()?)
        }
        "task" => {
            if !user.can(TaskPolicy::view_any, ()).await? {
                return Ok(None);
            }
            let record = tasks::open_record(user, Some(id)).await?;
            Ok(record.map(serde_json::to_value).transpose()?)
        }
        "note" => {
            if !user.can(NotePolicy::view_any, ()).await? {
                return Ok(None);
            }
            let record = notes::open_record(user, Some(id)).await?;
            Ok(record.map(serde_json::to_value).transpose()?)
        }
        "committee" => {
            if !user.can(CommitteePolicy::view_any, ()).await? {
                return Ok(None);
            }
            let record = committees::open_record(user, Some(id)).await?;
            Ok(record.map(serde_json::to_value).transpose()?)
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
            Ok(record.map(serde_json::to_value).transpose()?)
        }
        "person" => {
            if !user.can(PersonPolicy::view_any, ()).await? {
                return Ok(None);
            }
            let record = people::open_record(user, Some(id)).await?;
            Ok(record.map(serde_json::to_value).transpose()?)
        }
        _ => Ok(None),
    }
}

/// Loads only the picker/lookup data required by the currently opened native entity detail panel.
pub async fn load_panel_context(
    user: &User,
    entity_type: Option<&str>,
) -> laravel::Result<Option<AssistantPanelContext>> {
    let Some(kind) = canonical_panel_type(entity_type) else {
        return Ok(None);
    };
    let viewer = user.viewer_scope().await?;
    let mut ctx = AssistantPanelContext::default();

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

/// ASST-B03, ASST-B04: check live governance & budget, persist the user turn, and stream the Assistant reply over SSE.
pub async fn stream_reply(
    user: User,
    mut thread: AssistantThread,
    message: String,
    locale: Locale,
) -> laravel::Result<Result<EventStream, AssistantError>> {
    user.authorize(AssistantThreadPolicy::update, &thread).await?;

    if !chat_enabled_for(&user).await? {
        return Ok(Err(AssistantError::Disabled));
    }

    let attempts = match providers::plan_attempts(AiModality::Text, Some(&user), None).await? {
        Ok(attempts) => attempts,
        Err(PolicyRefusal::Disabled | PolicyRefusal::ActorInactive | PolicyRefusal::ActorNotAllowed) => {
            return Ok(Err(AssistantError::Disabled));
        }
        Err(PolicyRefusal::NotConfigured | PolicyRefusal::CredentialsUnreadable | PolicyRefusal::MissingApiKey) => {
            return Ok(Err(AssistantError::NotConfigured));
        }
        Err(PolicyRefusal::DestinationBlocked(reason)) => return Ok(Err(AssistantError::DestinationBlocked(reason))),
        Err(PolicyRefusal::DestinationChanged) => {
            return Ok(Err(AssistantError::DestinationBlocked("destination_changed")));
        }
    };

    let primary = attempts[0].clone();
    let fallback = attempts.get(1).map(|attempt| attempt.target.clone());

    let max_cost_micros = attempts.iter().try_fold(0_u64, |acc, attempt| {
        capabilities::text_cost_micros(
            attempt.pricing,
            MAX_CHAT_INPUT_TOKENS_RESERVE,
            MAX_CHAT_OUTPUT_TOKENS_RESERVE,
        )
        .map(|cost| acc.saturating_add(cost))
    });

    let reservation = match budget::reserve(ReservationRequest {
        actor_id: Some(user.id),
        capability: ASSISTANT_CHAT_CAPABILITY.to_owned(),
        source_type: Some("assistant_thread".to_owned()),
        source_id: Some(thread.id),
        source_revision: None,
        generation: 1,
        provider: primary.provider.as_str().to_owned(),
        model: primary.model.clone(),
        destination_kind: primary.endpoint.destination_kind().to_owned(),
        destination_label: primary.endpoint.destination_label.clone(),
        max_cost_micros,
    })
    .await?
    {
        Ok(reservation) => reservation,
        Err(
            BudgetRefusal::AssistantChatLimitExceeded { .. }
            | BudgetRefusal::MonthlyLimitExceeded { .. }
            | BudgetRefusal::BackfillLimitExceeded { .. }
            | BudgetRefusal::AssistantVoiceLimitExceeded { .. },
        ) => return Ok(Err(AssistantError::BudgetReached)),
        Err(BudgetRefusal::UnpricedUnderHardCap) => return Ok(Err(AssistantError::BudgetReached)),
    };

    let trimmed_message = message.trim().to_owned();
    let now = laravel::now();
    let next_title = if thread.title.trim().is_empty() {
        derive_title(&trimmed_message)
    } else {
        thread.title.clone()
    };

    update!(thread {
        title: next_title.clone(),
        last_activity_at: now,
    })
    .await?;

    let user_turn = create!(AssistantTurn {
        thread_id: thread.id,
        role: AssistantTurnRole::User,
        content: trimmed_message.clone(),
        status: AssistantTurnStatus::Completed,
        tool_activity: DbJson(Vec::new()),
        citations: DbJson(Vec::new()),
        meta: DbJson(json!({})),
    })
    .await?;

    let viewer = user.viewer_scope().await?;
    let live_context = match (thread.context_entity_type.as_deref(), thread.context_entity_id) {
        (Some(kind), Some(id)) => {
            let titles = resolve_live_titles(viewer, &[AssistantCitationRef::stored(kind, id, None)]).await?;
            resolve_context_from_map(Some(kind), Some(id), &titles).map(|pill| AssistantContext {
                entity_type: pill.entity_type,
                id: pill.id,
                title: pill.title,
            })
        }
        _ => None,
    };

    let workspace_name = settings::text("workspace.name").await?;
    let assistant_name = settings::get("ai.assistant_name")
        .await?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let personality = settings::get("ai.assistant_personality")
        .await?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let today_str = today()?.to_string();
    let tz = timezone();
    let collector: SharedCollector = Arc::new(Mutex::new(ToolRunCollector::default()));
    let conversation_id = thread.conversation_id.clone();

    let user_turn_view = TurnView {
        id: user_turn.id,
        role: user_turn.role,
        content: user_turn.content,
        status: user_turn.status,
        tool_activity: Vec::new(),
        citations: Vec::new(),
        visuals: Vec::new(),
        proposals: Vec::new(),
        created_at: user_turn.created_at,
    };

    let stream = EventStream::channel(async move |sender| {
        let _ = sender
            .send(SseEvent::new(
                "turn_start",
                HttpJson(json!({
                    "user_turn": user_turn_view,
                    "thread_title": next_title,
                })),
            ))
            .await;

        let agent = ExecutiveAssistantAgent {
            user_id: user.id,
            locale,
            workspace_name,
            assistant_name,
            personality,
            today: today_str,
            timezone: tz,
            context: live_context,
            temporary_mode: false,
            collector: Arc::clone(&collector),
            provider: primary.target.clone(),
            model: primary.model.clone(),
            fallback,
        };

        let mut ai_stream = agent
            .for_user(&user)
            .conversation(conversation_id)
            .prompt(&trimmed_message)
            .stream();

        let mut partial_text = String::new();
        let mut delta_filter = LiveCitationFilter::default();
        let mut emitted_steps = 0_usize;

        loop {
            tokio::select! {
                _ = sender.closed() => {
                    // ASST-B04: client clicked Stop or disconnected; persist partial text & settle budget cleanly.
                    let (raw_steps, raw_citations) = snapshot_collector(&collector);
                    let cleaned = sanitize_and_filter_citations(viewer, &partial_text, &raw_citations).await?;
                    if !cleaned.content.trim().is_empty() || !raw_steps.is_empty() {
                        let stored_steps = strip_step_titles(&raw_steps);
                        let stored_citations = strip_citation_titles(&cleaned.citations);
                        let _ = create!(AssistantTurn {
                            thread_id: thread.id,
                            role: AssistantTurnRole::Assistant,
                            content: cleaned.content,
                            status: AssistantTurnStatus::Stopped,
                            tool_activity: DbJson(stored_steps),
                            citations: DbJson(stored_citations),
                            meta: DbJson(json!({ "stopped": true })),
                        })
                        .await;
                    }
                    let settlement = if partial_text.is_empty() {
                        Settlement::Cancelled { attempts: 1 }
                    } else {
                        let est_out = u64::try_from(partial_text.len() / 4).unwrap_or(1).max(1);
                        let actual_micros = capabilities::text_cost_micros(primary.pricing, 256, est_out).unwrap_or(0);
                        Settlement::Completed {
                            actual_micros,
                            input_tokens: 256,
                            output_tokens: est_out,
                            audio_seconds: 0,
                            attempts: 1,
                        }
                    };
                    let _ = budget::settle(reservation.run_id, settlement).await;
                    return Ok(());
                }
                next_item = ai_stream.next() => {
                    let Some(event_result) = next_item else {
                        break;
                    };
                    match event_result {
                        Ok(AiEvent::TextDelta { delta, .. }) => {
                            if !delta.is_empty() {
                                partial_text.push_str(&delta);
                                let allowed = collector_citation_keys(&collector);
                                let safe_chunk = delta_filter.push(&delta, &allowed);
                                if !safe_chunk.is_empty()
                                    && sender
                                        .send(SseEvent::new("text_delta", HttpJson(json!({ "delta": safe_chunk }))))
                                        .await
                                        .is_err()
                                {
                                    // Will trigger cleanup if closed on next iteration; handle immediately here too.
                                    persist_stopped_turn(&thread, viewer, &partial_text, &collector, reservation.run_id, primary.pricing).await;
                                    return Ok(());
                                }
                            }
                        }
                        Ok(AiEvent::ToolResult { .. }) => {
                            let (raw_steps, _) = snapshot_collector(&collector);
                            if raw_steps.len() > emitted_steps {
                                emitted_steps = raw_steps.len();
                                let hydrated = hydrate_steps(viewer, &raw_steps).await?;
                                if sender
                                    .send(SseEvent::new("tool_activity", HttpJson(json!({ "steps": hydrated }))))
                                    .await
                                    .is_err()
                                {
                                    persist_stopped_turn(&thread, viewer, &partial_text, &collector, reservation.run_id, primary.pricing).await;
                                    return Ok(());
                                }
                            }
                        }
                        Ok(AiEvent::Finished(response)) => {
                            if let Some(conv_id) = response.conversation_id.clone()
                                && thread.conversation_id.as_deref() != Some(conv_id.as_str())
                            {
                                let _ = update!(thread {
                                    conversation_id: Some(conv_id),
                                    last_activity_at: laravel::now(),
                                })
                                .await;
                            } else {
                                let _ = update!(thread {
                                    last_activity_at: laravel::now(),
                                })
                                .await;
                            }

                            let final_text = if response.output.is_empty() {
                                partial_text.clone()
                            } else {
                                response.output.clone()
                            };
                            let (raw_steps, raw_citations) = snapshot_collector(&collector);
                            let cleaned = sanitize_and_filter_citations(viewer, &final_text, &raw_citations).await?;

                            let stored_steps = strip_step_titles(&raw_steps);
                            let stored_citations = strip_citation_titles(&cleaned.citations);
                            let saved_turn = create!(AssistantTurn {
                                thread_id: thread.id,
                                role: AssistantTurnRole::Assistant,
                                content: cleaned.content.clone(),
                                status: AssistantTurnStatus::Completed,
                                tool_activity: DbJson(stored_steps),
                                citations: DbJson(stored_citations),
                                meta: DbJson(json!({ "model": response.model })),
                            })
                            .await?;

                            let input_tokens = response.usage.input_tokens;
                            let output_tokens = response.usage.output_tokens;
                            let actual_micros =
                                capabilities::text_cost_micros(primary.pricing, input_tokens, output_tokens)
                                    .unwrap_or(0);
                            let _ = budget::settle(
                                reservation.run_id,
                                Settlement::Completed {
                                    actual_micros,
                                    input_tokens,
                                    output_tokens,
                                    audio_seconds: 0,
                                    attempts: 1,
                                },
                            )
                            .await;

                            let hydrated_steps = hydrate_steps(viewer, &raw_steps).await?;
                            let visuals = build_visual_cards(&user, &cleaned.citations).await?;
                            let staged_proposals = collector
                                .lock()
                                .map(|guard| guard.snapshot_proposals())
                                .unwrap_or_default();
                            let proposals = assistant_proposals::persist_draft_proposals(
                                &user,
                                thread.id,
                                saved_turn.id,
                                staged_proposals,
                            )
                            .await?;
                            let turn_view = TurnView {
                                id: saved_turn.id,
                                role: saved_turn.role,
                                content: cleaned.content,
                                status: saved_turn.status,
                                tool_activity: hydrated_steps,
                                citations: cleaned.citations,
                                visuals,
                                proposals,
                                created_at: saved_turn.created_at,
                            };

                            let _ = sender
                                .send(SseEvent::new("done", HttpJson(json!({ "turn": turn_view }))))
                                .await;
                            return Ok(());
                        }
                        Ok(_) => {}
                        Err(error) => {
                            let reason = providers::classify_provider_error(&error);
                            let settlement = if reason == "timeout" {
                                Settlement::Uncertain {
                                    held_micros: reservation.reserved_micros,
                                    attempts: 1,
                                    error_code: reason,
                                }
                            } else {
                                Settlement::Failed {
                                    actual_micros: 0,
                                    input_tokens: 0,
                                    output_tokens: 0,
                                    audio_seconds: 0,
                                    attempts: 1,
                                    error_code: reason,
                                }
                            };
                            let _ = budget::settle(reservation.run_id, settlement).await;

                            // Persist any partial text streamed before the transport drop.
                            if !partial_text.trim().is_empty() {
                                let (raw_steps, raw_citations) = snapshot_collector(&collector);
                                if let Ok(cleaned) = sanitize_and_filter_citations(viewer, &partial_text, &raw_citations).await {
                                    let _ = create!(AssistantTurn {
                                        thread_id: thread.id,
                                        role: AssistantTurnRole::Assistant,
                                        content: cleaned.content,
                                        status: AssistantTurnStatus::Failed,
                                        tool_activity: DbJson(strip_step_titles(&raw_steps)),
                                        citations: DbJson(strip_citation_titles(&cleaned.citations)),
                                        meta: DbJson(json!({ "error_code": reason })),
                                    })
                                    .await;
                                }
                            }

                            let _ = sender
                                .send(SseEvent::new("error", HttpJson(json!({ "code": reason }))))
                                .await;
                            return Ok(());
                        }
                    }
                }
            }
        }

        // Stream ended unexpectedly without Finished.
        persist_stopped_turn(&thread, viewer, &partial_text, &collector, reservation.run_id, primary.pricing).await;
        Ok(())
    })
    .without_end_event();

    Ok(Ok(stream))
}

/// ASST-B08: stream an ephemeral private reply over SSE with zero database persistence.
/// Nothing is written to `assistant_threads`, `assistant_turns`, `agent_conversations`, or
/// `agent_conversation_messages`; conversation history lives strictly in the caller's browser memory.
pub async fn stream_temporary_reply(
    user: User,
    message: String,
    history: Vec<TemporaryHistoryMessage>,
    locale: Locale,
) -> laravel::Result<Result<EventStream, AssistantError>> {
    if !chat_enabled_for(&user).await? {
        return Ok(Err(AssistantError::Disabled));
    }

    let attempts = match providers::plan_attempts(AiModality::Text, Some(&user), None).await? {
        Ok(attempts) => attempts,
        Err(PolicyRefusal::Disabled | PolicyRefusal::ActorInactive | PolicyRefusal::ActorNotAllowed) => {
            return Ok(Err(AssistantError::Disabled));
        }
        Err(PolicyRefusal::NotConfigured | PolicyRefusal::CredentialsUnreadable | PolicyRefusal::MissingApiKey) => {
            return Ok(Err(AssistantError::NotConfigured));
        }
        Err(PolicyRefusal::DestinationBlocked(reason)) => return Ok(Err(AssistantError::DestinationBlocked(reason))),
        Err(PolicyRefusal::DestinationChanged) => {
            return Ok(Err(AssistantError::DestinationBlocked("destination_changed")));
        }
    };

    let primary = attempts[0].clone();
    let fallback = attempts.get(1).map(|attempt| attempt.target.clone());

    let max_cost_micros = attempts.iter().try_fold(0_u64, |acc, attempt| {
        capabilities::text_cost_micros(
            attempt.pricing,
            MAX_CHAT_INPUT_TOKENS_RESERVE,
            MAX_CHAT_OUTPUT_TOKENS_RESERVE,
        )
        .map(|cost| acc.saturating_add(cost))
    });

    let reservation = match budget::reserve(ReservationRequest {
        actor_id: Some(user.id),
        capability: ASSISTANT_CHAT_CAPABILITY.to_owned(),
        source_type: Some("assistant_temporary".to_owned()),
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: primary.provider.as_str().to_owned(),
        model: primary.model.clone(),
        destination_kind: primary.endpoint.destination_kind().to_owned(),
        destination_label: primary.endpoint.destination_label.clone(),
        max_cost_micros,
    })
    .await?
    {
        Ok(res) => res,
        Err(
            BudgetRefusal::AssistantChatLimitExceeded { .. }
            | BudgetRefusal::MonthlyLimitExceeded { .. }
            | BudgetRefusal::BackfillLimitExceeded { .. }
            | BudgetRefusal::AssistantVoiceLimitExceeded { .. }
            | BudgetRefusal::UnpricedUnderHardCap,
        ) => return Ok(Err(AssistantError::BudgetReached)),
    };

    let trimmed_message = message.trim().to_owned();
    let viewer = user.viewer_scope().await?;
    let workspace_name = settings::text("workspace.name").await?;
    let assistant_name = settings::get("ai.assistant_name")
        .await?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let personality = settings::get("ai.assistant_personality")
        .await?
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let today_str = today()?.to_string();
    let tz = timezone();
    let collector: SharedCollector = Arc::new(Mutex::new(ToolRunCollector::default()));

    // Keep the most recent 30 in-memory turns, bounded in length.
    let prior_messages: Vec<AiMessage> = history
        .into_iter()
        .rev()
        .take(30)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .filter_map(|item| {
            let trimmed: String = item.content.trim().chars().take(8_000).collect();
            if trimmed.is_empty() {
                return None;
            }
            match item.role.as_str() {
                "user" => Some(AiMessage::user(trimmed)),
                "assistant" => Some(AiMessage::assistant(trimmed)),
                _ => None,
            }
        })
        .collect();

    let user_turn_view = TurnView {
        id: Uuid::new_v4(),
        role: AssistantTurnRole::User,
        content: trimmed_message.clone(),
        status: AssistantTurnStatus::Completed,
        tool_activity: Vec::new(),
        citations: Vec::new(),
        visuals: Vec::new(),
        proposals: Vec::new(),
        created_at: laravel::now().into(),
    };

    let stream = EventStream::channel(async move |sender| {
        let _ = sender
            .send(SseEvent::new(
                "turn_start",
                HttpJson(json!({
                    "user_turn": user_turn_view,
                    "thread_title": "",
                })),
            ))
            .await;

        let agent = ExecutiveAssistantAgent {
            user_id: user.id,
            locale,
            workspace_name,
            assistant_name,
            personality,
            today: today_str,
            timezone: tz,
            context: None,
            temporary_mode: true,
            collector: Arc::clone(&collector),
            provider: primary.target.clone(),
            model: primary.model.clone(),
            fallback,
        };

        let mut ai_stream = agent.prompt(&trimmed_message).messages(prior_messages).stream();

        let mut partial_text = String::new();
        let mut emitted_steps = 0usize;
        let mut delta_filter = LiveCitationFilter::default();

        loop {
            tokio::select! {
                biased;
                _ = sender.closed() => {
                    let settlement = if partial_text.trim().is_empty() {
                        Settlement::Failed {
                            actual_micros: 0,
                            input_tokens: 0,
                            output_tokens: 0,
                            audio_seconds: 0,
                            attempts: 1,
                            error_code: "stopped",
                        }
                    } else {
                        let est_output = (partial_text.chars().count() as u64 / 4).max(1);
                        let actual_micros =
                            capabilities::text_cost_micros(primary.pricing, 0, est_output).unwrap_or(0);
                        Settlement::Completed {
                            actual_micros,
                            input_tokens: 0,
                            output_tokens: est_output,
                            audio_seconds: 0,
                            attempts: 1,
                        }
                    };
                    let _ = budget::settle(reservation.run_id, settlement).await;
                    return Ok(());
                }
                next_item = ai_stream.next() => {
                    let Some(event_result) = next_item else {
                        break;
                    };
                    match event_result {
                        Ok(AiEvent::TextDelta { delta, .. }) => {
                            if !delta.is_empty() {
                                partial_text.push_str(&delta);
                                let allowed = collector_citation_keys(&collector);
                                let safe_chunk = delta_filter.push(&delta, &allowed);
                                if !safe_chunk.is_empty()
                                    && sender
                                        .send(SseEvent::new("text_delta", HttpJson(json!({ "delta": safe_chunk }))))
                                        .await
                                        .is_err()
                                {
                                    let _ = budget::settle(
                                        reservation.run_id,
                                        Settlement::Failed {
                                            actual_micros: 0,
                                            input_tokens: 0,
                                            output_tokens: 0,
                                            audio_seconds: 0,
                                            attempts: 1,
                                            error_code: "stopped",
                                        },
                                    )
                                    .await;
                                    return Ok(());
                                }
                            }
                        }
                        Ok(AiEvent::ToolResult { .. }) => {
                            let (raw_steps, _) = snapshot_collector(&collector);
                            if raw_steps.len() > emitted_steps {
                                emitted_steps = raw_steps.len();
                                let hydrated = hydrate_steps(viewer, &raw_steps).await?;
                                if sender
                                    .send(SseEvent::new("tool_activity", HttpJson(json!({ "steps": hydrated }))))
                                    .await
                                    .is_err()
                                {
                                    return Ok(());
                                }
                            }
                        }
                        Ok(AiEvent::Finished(response)) => {
                            let final_text = if response.output.is_empty() {
                                partial_text.clone()
                            } else {
                                response.output.clone()
                            };
                            let (raw_steps, raw_citations) = snapshot_collector(&collector);
                            let cleaned = sanitize_and_filter_citations(viewer, &final_text, &raw_citations).await?;

                            let input_tokens = response.usage.input_tokens;
                            let output_tokens = response.usage.output_tokens;
                            let actual_micros =
                                capabilities::text_cost_micros(primary.pricing, input_tokens, output_tokens)
                                    .unwrap_or(0);
                            let _ = budget::settle(
                                reservation.run_id,
                                Settlement::Completed {
                                    actual_micros,
                                    input_tokens,
                                    output_tokens,
                                    audio_seconds: 0,
                                    attempts: 1,
                                },
                            )
                            .await;

                            let hydrated_steps = hydrate_steps(viewer, &raw_steps).await?;
                            let visuals = build_visual_cards(&user, &cleaned.citations).await?;
                            let turn_view = TurnView {
                                id: Uuid::new_v4(),
                                role: AssistantTurnRole::Assistant,
                                content: cleaned.content,
                                status: AssistantTurnStatus::Completed,
                                tool_activity: hydrated_steps,
                                citations: cleaned.citations,
                                visuals,
                                proposals: Vec::new(),
                                created_at: laravel::now().into(),
                            };

                            let _ = sender
                                .send(SseEvent::new("done", HttpJson(json!({ "turn": turn_view }))))
                                .await;
                            return Ok(());
                        }
                        Ok(_) => {}
                        Err(error) => {
                            let reason = providers::classify_provider_error(&error);
                            let settlement = if reason == "timeout" {
                                Settlement::Uncertain {
                                    held_micros: reservation.reserved_micros,
                                    attempts: 1,
                                    error_code: reason,
                                }
                            } else {
                                Settlement::Failed {
                                    actual_micros: 0,
                                    input_tokens: 0,
                                    output_tokens: 0,
                                    audio_seconds: 0,
                                    attempts: 1,
                                    error_code: reason,
                                }
                            };
                            let _ = budget::settle(reservation.run_id, settlement).await;

                            let _ = sender
                                .send(SseEvent::new("error", HttpJson(json!({ "code": reason }))))
                                .await;
                            return Ok(());
                        }
                    }
                }
            }
        }

        let _ = budget::settle(
            reservation.run_id,
            Settlement::Failed {
                actual_micros: 0,
                input_tokens: 0,
                output_tokens: 0,
                audio_seconds: 0,
                attempts: 1,
                error_code: "stopped",
            },
        )
        .await;
        Ok(())
    })
    .without_end_event();

    Ok(Ok(stream))
}

async fn persist_stopped_turn(
    thread: &AssistantThread,
    viewer: Option<ViewerScope>,
    partial_text: &str,
    collector: &SharedCollector,
    run_id: Uuid,
    pricing: capabilities::ModelPricing,
) {
    let (raw_steps, raw_citations) = snapshot_collector(collector);
    if let Ok(cleaned) = sanitize_and_filter_citations(viewer, partial_text, &raw_citations).await
        && (!cleaned.content.trim().is_empty() || !raw_steps.is_empty())
    {
        let _ = create!(AssistantTurn {
            thread_id: thread.id,
            role: AssistantTurnRole::Assistant,
            content: cleaned.content,
            status: AssistantTurnStatus::Stopped,
            tool_activity: DbJson(strip_step_titles(&raw_steps)),
            citations: DbJson(strip_citation_titles(&cleaned.citations)),
            meta: DbJson(json!({ "stopped": true })),
        })
        .await;
    }
    let settlement = if partial_text.is_empty() {
        Settlement::Cancelled { attempts: 1 }
    } else {
        let est_out = u64::try_from(partial_text.len() / 4).unwrap_or(1).max(1);
        let actual_micros = capabilities::text_cost_micros(pricing, 256, est_out).unwrap_or(0);
        Settlement::Completed {
            actual_micros,
            input_tokens: 256,
            output_tokens: est_out,
            audio_seconds: 0,
            attempts: 1,
        }
    };
    let _ = budget::settle(run_id, settlement).await;
}

fn snapshot_collector(collector: &SharedCollector) -> (Vec<ToolActivityStep>, Vec<AssistantCitationRef>) {
    collector.lock().map(|guard| guard.snapshot()).unwrap_or_default()
}

fn collector_citation_keys(collector: &SharedCollector) -> HashSet<(String, Uuid)> {
    snapshot_collector(collector)
        .1
        .into_iter()
        .map(|item| (item.entity_type, item.id))
        .collect()
}

/// Buffers incomplete `[[cite:...]]` markers during live SSE streaming so unauthorized or hallucinated
/// citation UUIDs never reach the wire even in `text_delta` frames (`ASST-B02`).
#[derive(Default)]
struct LiveCitationFilter {
    pending: String,
}

impl LiveCitationFilter {
    fn push(&mut self, delta: &str, allowed: &HashSet<(String, Uuid)>) -> String {
        self.pending.push_str(delta);
        let mut out = String::new();

        loop {
            let Some(start) = self.pending.find("[[") else {
                // Keep a single trailing '[' in case the next delta starts with '['.
                if self.pending.ends_with('[') {
                    let split = self.pending.len() - 1;
                    out.push_str(&self.pending[..split]);
                    self.pending.drain(..split);
                } else {
                    out.push_str(&self.pending);
                    self.pending.clear();
                }
                break;
            };

            if start > 0 {
                out.push_str(&self.pending[..start]);
                self.pending.drain(..start);
            }

            let Some(end_offset) = self.pending.find("]]") else {
                // If this cannot be a `[[cite:` marker, flush it immediately.
                if self.pending.len() >= 7 && !self.pending.starts_with("[[cite:") {
                    out.push_str(&self.pending[..2]);
                    self.pending.drain(..2);
                    continue;
                }
                break;
            };

            let token_end = end_offset + 2;
            let token = self.pending[..token_end].to_owned();
            self.pending.drain(..token_end);

            if let Some(body) = token.strip_prefix("[[cite:").and_then(|s| s.strip_suffix("]]")) {
                if let Some((kind, id_str)) = body.split_once(':')
                    && let Ok(uuid) = id_str.trim().parse::<Uuid>()
                    && allowed.contains(&(kind.trim().to_owned(), uuid))
                {
                    out.push_str(&format!("[[cite:{}:{uuid}]]", kind.trim()));
                }
            } else {
                out.push_str(&token);
            }
        }

        out
    }
}

fn derive_title(message: &str) -> String {
    let collapsed: String = message.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut title: String = collapsed.chars().take(MAX_TITLE_CHARS).collect();
    if collapsed.chars().count() > MAX_TITLE_CHARS {
        title.push('…');
    }
    title
}

fn strip_citation_titles(citations: &[AssistantCitationRef]) -> Vec<AssistantCitationRef> {
    citations
        .iter()
        .map(|c| AssistantCitationRef::stored(&c.entity_type, c.id, c.committee_id))
        .collect()
}

fn strip_step_titles(steps: &[ToolActivityStep]) -> Vec<ToolActivityStep> {
    steps
        .iter()
        .map(|step| ToolActivityStep {
            area: step.area.clone(),
            source_count: step.source_count,
            records: strip_citation_titles(&step.records),
        })
        .collect()
}

struct CleanedReply {
    content: String,
    citations: Vec<AssistantCitationRef>,
}

/// Parse `[[cite:entity_type:uuid]]` tokens in `content`, verify live visibility for `viewer`,
/// strip any invalid/inaccessible tokens, and return the hydrated citation list (`ASST-B02`, `ASST-B07`).
async fn sanitize_and_filter_citations(
    viewer: Option<ViewerScope>,
    content: &str,
    tool_citations: &[AssistantCitationRef],
) -> laravel::Result<CleanedReply> {
    let parsed_tokens = extract_inline_citation_tokens(content);
    let mut candidate_refs: Vec<AssistantCitationRef> = tool_citations.to_vec();
    for (kind, id) in &parsed_tokens {
        if !candidate_refs.iter().any(|c| c.entity_type == *kind && c.id == *id) {
            candidate_refs.push(AssistantCitationRef::stored(kind, *id, None));
        }
    }

    let live_titles = resolve_live_titles(viewer, &candidate_refs).await?;
    let mut allowed_map: HashMap<(String, Uuid), AssistantCitationRef> = HashMap::new();
    for mut item in candidate_refs {
        if let Some((title, committee_id)) = live_titles.get(&(item.entity_type.clone(), item.id)) {
            item.title = title.clone();
            if item.committee_id.is_none() {
                item.committee_id = *committee_id;
            }
            allowed_map.insert((item.entity_type.clone(), item.id), item);
        }
    }

    // Rewrite text: keep valid visible [[cite:kind:id]] tokens, strip any inaccessible or malformed ones.
    let mut cleaned_content = String::with_capacity(content.len());
    let mut referenced_order: Vec<AssistantCitationRef> = Vec::new();
    let mut seen_out = HashSet::new();
    let mut rest = content;

    while let Some(start) = rest.find("[[cite:") {
        cleaned_content.push_str(&rest[..start]);
        let after_prefix = &rest[start + 7..];
        let Some(end) = after_prefix.find("]]") else {
            cleaned_content.push_str(&rest[start..]);
            rest = "";
            break;
        };
        let token_body = &after_prefix[..end];
        if let Some((kind, id_str)) = token_body.split_once(':')
            && let Ok(uuid) = id_str.trim().parse::<Uuid>()
            && let Some(valid_ref) = allowed_map.get(&(kind.trim().to_owned(), uuid))
        {
            cleaned_content.push_str(&format!("[[cite:{}:{}]]", valid_ref.entity_type, valid_ref.id));
            if seen_out.insert((valid_ref.entity_type.clone(), valid_ref.id)) {
                referenced_order.push(valid_ref.clone());
            }
        }
        rest = &after_prefix[end + 2..];
    }
    cleaned_content.push_str(rest);

    // If the model didn't embed inline tokens, still attach up to 6 verified records returned by tools.
    if referenced_order.is_empty() {
        for item in tool_citations {
            if let Some(valid_ref) = allowed_map.get(&(item.entity_type.clone(), item.id))
                && seen_out.insert((valid_ref.entity_type.clone(), valid_ref.id))
            {
                referenced_order.push(valid_ref.clone());
                if referenced_order.len() >= 6 {
                    break;
                }
            }
        }
    }

    Ok(CleanedReply {
        content: cleaned_content,
        citations: referenced_order,
    })
}

fn extract_inline_citation_tokens(text: &str) -> Vec<(String, Uuid)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("[[cite:") {
        let after = &rest[start + 7..];
        let Some(end) = after.find("]]") else {
            break;
        };
        if let Some((kind, id_str)) = after[..end].split_once(':')
            && let Ok(uuid) = id_str.trim().parse::<Uuid>()
        {
            out.push((kind.trim().to_owned(), uuid));
        }
        rest = &after[end + 2..];
    }
    out
}

async fn resolve_requested_context(
    viewer: Option<ViewerScope>,
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
) -> laravel::Result<(Option<String>, Option<Uuid>, Option<ContextPillView>)> {
    let (Some(kind), Some(id)) = (entity_type.map(str::trim), entity_id) else {
        return Ok((None, None, None));
    };
    if !VALID_CONTEXT_TYPES.contains(&kind) {
        return Ok((None, None, None));
    }

    let titles = resolve_live_titles(viewer, &[AssistantCitationRef::stored(kind, id, None)]).await?;
    let Some(pill) = resolve_context_from_map(Some(kind), Some(id), &titles) else {
        // ASST-B02: inaccessible or missing context records are silently ignored so existence is never leaked.
        return Ok((None, None, None));
    };

    Ok((Some(kind.to_owned()), Some(id), Some(pill)))
}

fn resolve_context_from_map(
    entity_type: Option<&str>,
    entity_id: Option<Uuid>,
    titles: &HashMap<(String, Uuid), (String, Option<Uuid>)>,
) -> Option<ContextPillView> {
    let kind = entity_type?;
    let id = entity_id?;
    let (title, _) = titles.get(&(kind.to_owned(), id))?;
    Some(ContextPillView {
        entity_type: kind.to_owned(),
        id,
        title: title.clone(),
    })
}

async fn hydrate_steps(
    viewer: Option<ViewerScope>,
    steps: &[ToolActivityStep],
) -> laravel::Result<Vec<ToolActivityStep>> {
    let refs: Vec<AssistantCitationRef> = steps.iter().flat_map(|s| s.records.iter().cloned()).collect();
    let titles = resolve_live_titles(viewer, &refs).await?;
    Ok(hydrate_steps_with_map(steps, &titles))
}

fn hydrate_steps_with_map(
    steps: &[ToolActivityStep],
    titles: &HashMap<(String, Uuid), (String, Option<Uuid>)>,
) -> Vec<ToolActivityStep> {
    steps
        .iter()
        .map(|step| {
            let records: Vec<AssistantCitationRef> = step
                .records
                .iter()
                .filter_map(|rec| {
                    let (title, committee_id) = titles.get(&(rec.entity_type.clone(), rec.id))?;
                    Some(AssistantCitationRef {
                        entity_type: rec.entity_type.clone(),
                        id: rec.id,
                        committee_id: rec.committee_id.or(*committee_id),
                        title: title.clone(),
                    })
                })
                .collect();
            ToolActivityStep {
                area: step.area.clone(),
                source_count: u32::try_from(records.len()).unwrap_or(step.source_count),
                records,
            }
        })
        .collect()
}

fn hydrate_turn(turn: AssistantTurn, titles: &HashMap<(String, Uuid), (String, Option<Uuid>)>) -> TurnView {
    let tool_activity = hydrate_steps_with_map(&turn.tool_activity.0, titles);
    let citations: Vec<AssistantCitationRef> = turn
        .citations
        .0
        .into_iter()
        .filter_map(|rec| {
            let (title, committee_id) = titles.get(&(rec.entity_type.clone(), rec.id))?;
            Some(AssistantCitationRef {
                entity_type: rec.entity_type,
                id: rec.id,
                committee_id: rec.committee_id.or(*committee_id),
                title: title.clone(),
            })
        })
        .collect();

    TurnView {
        id: turn.id,
        role: turn.role,
        content: turn.content,
        status: turn.status,
        tool_activity,
        citations,
        visuals: Vec::new(),
        proposals: Vec::new(),
        created_at: turn.created_at,
    }
}

const MAX_VISUAL_CARDS: usize = 6;

async fn build_visual_cards(user: &User, citations: &[AssistantCitationRef]) -> laravel::Result<Vec<VisualCard>> {
    let today_date = today()?;
    let mut cards = Vec::new();
    let mut seen = HashSet::new();

    for citation in citations {
        if cards.len() >= MAX_VISUAL_CARDS {
            break;
        }
        if !seen.insert((citation.entity_type.clone(), citation.id)) {
            continue;
        }
        match citation.entity_type.as_str() {
            "kpi" => {
                if let Some(detail) = kpis::open_record(user, Some(citation.id)).await? {
                    let mut trend: Vec<f64> = detail
                        .readings
                        .iter()
                        .filter(|r| !r.future)
                        .take(8)
                        .map(|r| r.value)
                        .collect();
                    trend.reverse();

                    cards.push(VisualCard::Kpi {
                        id: detail.row.id,
                        title: detail.row.name,
                        category: detail.row.category,
                        unit: detail.row.unit,
                        direction: detail.row.direction,
                        status: detail.row.meta.status,
                        value: detail.row.meta.value,
                        current: detail.row.meta.current,
                        current_date: detail.row.meta.current_date.map(|d| d.to_string()),
                        target: detail.row.meta.effective_target,
                        achievement: detail.row.meta.achievement,
                        percent_change: detail.row.meta.percent_change,
                        owner: detail.row.owner.map(|o| o.name),
                        trend,
                    });
                }
            }
            "task" => {
                if let Some(detail) = tasks::open_record(user, Some(citation.id)).await? {
                    let overdue =
                        !detail.row.status.is_finished() && detail.row.due_date.is_some_and(|due| due < today_date);
                    cards.push(VisualCard::Task {
                        id: detail.row.id,
                        title: detail.row.title,
                        status: detail.row.status,
                        priority: detail.row.priority,
                        due_date: detail.row.due_date.map(|d| d.to_string()),
                        overdue,
                        owner: detail.row.owner.map(|o| o.name),
                        committee: detail.row.committee.map(|c| c.name),
                    });
                }
            }
            "committee" => {
                if let Some(detail) = committees::open_record(user, Some(citation.id)).await? {
                    let pending_decisions = detail
                        .decisions
                        .iter()
                        .filter(|d| d.status == DecisionStatus::PendingImplementation)
                        .count() as u64;
                    cards.push(VisualCard::Committee {
                        id: detail.row.id,
                        title: detail.row.name,
                        status: detail.row.status,
                        open_tasks: detail.row.stats.open,
                        overdue_tasks: detail.row.stats.overdue,
                        completed_tasks: detail.row.stats.completed,
                        pending_decisions,
                    });
                }
            }
            "person" => {
                if let Some(detail) = people::open_record(user, Some(citation.id)).await? {
                    let title = detail
                        .row
                        .display_name
                        .filter(|name| !name.trim().is_empty())
                        .unwrap_or(detail.row.full_name);
                    cards.push(VisualCard::Person {
                        id: detail.row.id,
                        title,
                        role_title: detail.row.role_title,
                        organization: detail.row.organization,
                        email: detail.row.email,
                        color_hue: detail.row.color_hue,
                        initials: detail.row.initials,
                        open_tasks: detail.tasks.len() as u64,
                    });
                }
            }
            _ => {}
        }
    }

    Ok(cards)
}

/// Batch-resolve live titles for `(entity_type, id)` strictly scoped to `viewer`.
/// Any record that was deleted or is inaccessible to `viewer` is omitted (`ASST-B02`).
pub(crate) async fn resolve_live_titles(
    viewer: Option<ViewerScope>,
    refs: &[AssistantCitationRef],
) -> laravel::Result<HashMap<(String, Uuid), (String, Option<Uuid>)>> {
    let mut task_ids = Vec::new();
    let mut note_ids = Vec::new();
    let mut committee_ids = Vec::new();
    let mut decision_ids = Vec::new();
    let mut kpi_ids = Vec::new();
    let mut person_ids = Vec::new();

    for item in refs {
        match item.entity_type.as_str() {
            "task" => task_ids.push(item.id),
            "note" => note_ids.push(item.id),
            "committee" => committee_ids.push(item.id),
            "decision" => decision_ids.push(item.id),
            "kpi" => kpi_ids.push(item.id),
            "person" => person_ids.push(item.id),
            _ => {}
        }
    }

    let mut out = HashMap::new();

    if !task_ids.is_empty() {
        let rows = Task::query()
            .filter(Task::live() & Task::id.is_in(task_ids))
            .filter(Task::directly_visible_to(viewer))
            .get()
            .await?;
        for row in rows {
            out.insert(("task".to_owned(), row.id), (row.title, row.committee_id));
        }
    }

    if !note_ids.is_empty() {
        let rows = Note::query()
            .filter(Note::live() & Note::id.is_in(note_ids))
            .filter(Note::visible_to(viewer))
            .get()
            .await?;
        for row in rows {
            out.insert(("note".to_owned(), row.id), (row.title, row.committee_id));
        }
    }

    if !committee_ids.is_empty() {
        let rows = Committee::query()
            .filter(Committee::live() & Committee::id.is_in(committee_ids))
            .filter(Committee::visible_to(viewer))
            .get()
            .await?;
        for row in rows {
            out.insert(("committee".to_owned(), row.id), (row.name, None));
        }
    }

    if !decision_ids.is_empty() {
        let visible_committee = match Committee::visible_to(viewer) {
            Some(scope) => Committee::live() & scope,
            None => Committee::live(),
        };
        let rows = CommitteeDecision::query()
            .filter(CommitteeDecision::live() & CommitteeDecision::id.is_in(decision_ids))
            .filter(CommitteeDecision::committee.exists_where(visible_committee))
            .get()
            .await?;
        for row in rows {
            out.insert(
                ("decision".to_owned(), row.id),
                (
                    format!("{} · {}", row.reference_code, row.title),
                    Some(row.committee_id),
                ),
            );
        }
    }

    if !kpi_ids.is_empty() {
        let rows = Kpi::query()
            .filter(Kpi::live() & Kpi::id.is_in(kpi_ids))
            .filter(Kpi::visible_to(viewer))
            .get()
            .await?;
        for row in rows {
            out.insert(("kpi".to_owned(), row.id), (row.name, None));
        }
    }

    if !person_ids.is_empty() {
        let rows = Person::query()
            .filter(Person::live() & Person::id.is_in(person_ids))
            .get()
            .await?;
        for row in rows {
            let label = row.display_name.filter(|s| !s.is_empty()).unwrap_or(row.full_name);
            out.insert(("person".to_owned(), row.id), (label, None));
        }
    }

    Ok(out)
}
