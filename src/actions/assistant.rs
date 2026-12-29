use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use laravel::ai::{Agent, Event as AiEvent, Message as AiMessage, Step};
use laravel::db::Json as DbJson;
use laravel::http::Json as HttpJson;
use laravel::http::sse::{Event as SseEvent, EventStream, Sender as SseSender};
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::stream::StreamExt;
use laravel::task;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::assistant_proposals::{self, AssistantProposalView};
use crate::actions::{account, ai_settings, committees, kpis, notes, objectives, people, settings, tasks};
use crate::ai::agents::{AssistantContext, ExecutiveAssistantAgent, MAX_OUTPUT_TOKENS, MAX_STEPS};
use crate::ai::budget::{self, ReservationRequest, Settlement, StreamHold};
use crate::ai::capabilities;
use crate::ai::providers::{self, PolicyRefusal, ResolvedAttempt};
use crate::ai::tools::assistant::{SharedCollector, ToolRunCollector};
use crate::models::{
    AiModality, AssistantCitationRef, AssistantThread, AssistantThreadPolicy, AssistantTurn, AssistantTurnRole,
    AssistantTurnStatus, Committee, CommitteeDecision, CommitteePolicy, Kpi, KpiPolicy, Note, NotePolicy, Person,
    PersonPolicy, Task, TaskPolicy, ToolActivityStep, User, ViewerScope,
};
use crate::support::kpis::Status as KpiStatus;
use crate::support::locale::Locale;
use crate::support::settings::ABOUT_ME;
use crate::support::tasks::{timezone, today};

const ASSISTANT_CHAT_CAPABILITY: &str = "assistant_chat";
/// What one step of a reply may read and write.
const MAX_CHAT_INPUT_TOKENS_RESERVE: u64 = 32_000;
const MAX_CHAT_OUTPUT_TOKENS_RESERVE: u64 = MAX_OUTPUT_TOKENS as u64;
/// How much of a chat the AI is reminded of. Together with the question it fits in the input reserved for a step.
const MAX_HISTORY_MESSAGES: usize = 40;
const MAX_HISTORY_CHARS: usize = 40_000;
const MAX_MESSAGE_CHARS: usize = 8_000;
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

/// How a KPI stood at one moment: all a glance card draws besides the name.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KpiStanding {
    pub status: KpiStatus,
    pub achievement: Option<f64>,
}

impl KpiStanding {
    /// Whether the two read the same on a card, which shows whole percents.
    fn reads_as(self, other: Self) -> bool {
        let percent = |standing: Self| standing.achievement.map(|ratio| (ratio * 100.0).round());

        percent(self) == percent(other)
    }
}

/// A KPI's standing as an answer saved it (`ASST-B11`). It names the KPI by its id alone, so the card still depends
/// on what the reader may see today.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct SavedKpi {
    id: Uuid,
    #[serde(flatten)]
    standing: KpiStanding,
}

/// Glance card for a cited KPI (`ASST-B07`), as it stood when the answer was given (`ASST-B11`).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VisualCard {
    Kpi {
        id: Uuid,
        title: String,
        #[serde(flatten)]
        standing: KpiStanding,
        /// Present only when the KPI reads differently today.
        now: Option<KpiStanding>,
    },
}

/// What the reader is told about the age of an answer's cards (`ASST-B11`).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResultsNote {
    /// The answer is from an earlier day, and so are its figures.
    Captured { day: Date },
    /// The answer was saved before figures were kept, so its cards show today's.
    Current,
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
    pub results_note: Option<ResultsNote>,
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

impl From<PolicyRefusal> for AssistantError {
    fn from(refusal: PolicyRefusal) -> Self {
        match refusal {
            PolicyRefusal::Disabled | PolicyRefusal::ActorInactive | PolicyRefusal::ActorNotAllowed => Self::Disabled,
            PolicyRefusal::NotConfigured | PolicyRefusal::CredentialsUnreadable | PolicyRefusal::MissingApiKey => {
                Self::NotConfigured
            }
            PolicyRefusal::DestinationBlocked(reason) => Self::DestinationBlocked(reason),
            PolicyRefusal::DestinationChanged => Self::DestinationBlocked("destination_changed"),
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

/// ASST-B01: a member's 100 most recent active threads, or their 100 most recent archived ones.
pub async fn list_threads(user: &User, archived: bool) -> laravel::Result<Vec<ThreadSummary>> {
    let viewer = user.viewer_scope().await?;
    let kept = if archived {
        AssistantThread::archived()
    } else {
        AssistantThread::active()
    };

    let threads = AssistantThread::query()
        .filter(AssistantThread::owned_by(user.id) & kept)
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
        return Ok(Vec::new());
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
        SELECT at.id, matched.content AS matched_content
        FROM assistant_threads at
        LEFT JOIN LATERAL (
            -- The reader sees a citation as a link, so the text searched is the text without its markers.
            SELECT shown.content
            FROM (
                SELECT regexp_replace(t.content, '\[\[cite:[^]]*\]\]', '', 'g') AS content, t.created_at
                FROM assistant_turns t
                WHERE t.thread_id = at.id
            ) shown
            WHERE shown.content ILIKE {pattern} ESCAPE '!'
            ORDER BY shown.created_at DESC
            LIMIT 1
        ) matched ON TRUE
        WHERE at.user_id = {user_id}
          AND at.deleted_at IS NULL
          AND (at.title ILIKE {pattern} ESCAPE '!' OR matched.content IS NOT NULL)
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
    let collapsed: String = content.split_whitespace().collect::<Vec<_>>().join(" ");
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

    // The newest 200, read from the end and shown in the order they were written.
    let mut turns = AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id))
        .order_by(AssistantTurn::created_at.desc())
        .order_by(AssistantTurn::id.desc())
        .limit(200)
        .get()
        .await?;
    turns.reverse();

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
    let today = today()?;
    let mut live = HashMap::new();
    for turn in turns {
        let saved: Option<Vec<SavedKpi>> = turn
            .meta
            .0
            .get("kpis")
            .and_then(|kpis| Deserialize::deserialize(kpis).ok());
        let mut view = hydrate_turn(turn, &titles);
        if view.role == AssistantTurnRole::Assistant {
            if !view.citations.is_empty() {
                view.visuals = kpi_cards(user, &view.citations, saved.as_deref(), &mut live).await?;
                if !view.visuals.is_empty() {
                    let day = view.created_at.in_tz(&timezone())?.date();
                    view.results_note = match saved {
                        None => Some(ResultsNote::Current),
                        Some(_) if day < today => Some(ResultsNote::Captured { day }),
                        Some(_) => None,
                    };
                }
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

/// ASST-B01: permanently delete a trashed Assistant thread and the AI's own copy of it.
pub async fn force_delete_thread(user: &User, thread: AssistantThread) -> laravel::Result<()> {
    user.authorize(AssistantThreadPolicy::delete, &thread).await?;

    erase_thread(thread).await
}

/// ADMIN-B48: erase the threads trashed before `before`, for the nightly trash purge.
pub async fn purge_trashed_threads(before: Timestamp) -> laravel::Result<u64> {
    let threads = AssistantThread::query()
        .filter(AssistantThread::deleted_at.lt(before))
        .get()
        .await?;
    let purged = threads.len() as u64;

    for thread in threads {
        erase_thread(thread).await?;
    }

    Ok(purged)
}

/// Chats from before the AI was reminded from the saved turns also have a copy in the framework's tables.
async fn erase_thread(thread: AssistantThread) -> laravel::Result<()> {
    let conversation_id = thread.conversation_id.clone();
    let participant = thread.user_id.to_string();
    let tag = thread.id.to_string();

    laravel::db::transaction(async |_| {
        laravel::db::query!(
            "DELETE FROM agent_conversation_messages WHERE conversation_id IN (
                 SELECT id FROM agent_conversations
                 WHERE id = {conversation_id}
                    OR (participant_id = {participant} AND meta::jsonb ->> 'assistant_thread_id' = {tag})
             )"
        )
        .delete()
        .await?;
        laravel::db::query!(
            "DELETE FROM agent_conversations
             WHERE id = {conversation_id}
                OR (participant_id = {participant} AND meta::jsonb ->> 'assistant_thread_id' = {tag})"
        )
        .delete()
        .await?;

        thread.delete().await?;
        Ok(())
    })
    .await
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

/// Who would answer, the backup included, and the most that could cost: every step of both, each at its longest.
async fn plan_reply(user: &User) -> laravel::Result<Result<(Vec<ResolvedAttempt>, Option<u64>), AssistantError>> {
    if !chat_enabled_for(user).await? {
        return Ok(Err(AssistantError::Disabled));
    }

    let attempts = match providers::plan_attempts(AiModality::Text, Some(user), None).await? {
        Ok(attempts) => attempts,
        Err(refusal) => return Ok(Err(refusal.into())),
    };
    let max_cost_micros = max_cost(&attempts);

    Ok(Ok((attempts, max_cost_micros)))
}

fn max_cost(attempts: &[ResolvedAttempt]) -> Option<u64> {
    let steps = MAX_STEPS as u64;

    attempts.iter().try_fold(0_u64, |total, attempt| {
        capabilities::text_cost_micros(
            attempt.pricing,
            steps * MAX_CHAT_INPUT_TOKENS_RESERVE,
            steps * MAX_CHAT_OUTPUT_TOKENS_RESERVE,
        )
        .map(|cost| total.saturating_add(cost))
    })
}

/// ASST-B03: what one reply sets aside, shown beside the monthly limit even while the chat is off. Nothing when no
/// model could answer.
pub async fn reply_cost(user: &User) -> laravel::Result<Option<u64>> {
    let attempts = providers::plan_attempts(AiModality::Text, Some(user), None).await?;

    Ok(attempts.ok().and_then(|attempts| max_cost(&attempts)))
}

/// ASST-B09: why a question asked now would be refused, asked before a thread is stored for it.
pub async fn refusal(user: &User) -> laravel::Result<Option<AssistantError>> {
    Ok(match plan_reply(user).await? {
        Err(refusal) => Some(refusal),
        Ok((_, cost)) if !budget::has_room_for_chat(cost).await? => Some(AssistantError::BudgetReached),
        Ok(_) => None,
    })
}

/// ASST-B03, ASST-B04, ASST-B08: check live governance and budget, then stream the Assistant's reply over SSE.
///
/// With a `thread` both turns are saved in it. Without one the chat is temporary: nothing is written to
/// `assistant_threads`, `assistant_turns` or the AI's conversation tables, and what was said before comes from
/// `history`, which lives only in the browser.
pub async fn stream_reply(
    user: User,
    mut thread: Option<AssistantThread>,
    message: String,
    history: Vec<TemporaryHistoryMessage>,
    locale: Locale,
) -> laravel::Result<Result<EventStream, AssistantError>> {
    if let Some(thread) = &thread {
        user.authorize(AssistantThreadPolicy::update, thread).await?;
    }

    let (attempts, max_cost_micros) = match plan_reply(&user).await? {
        Ok(plan) => plan,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let primary = attempts[0].clone();
    let source_type = if thread.is_some() {
        "assistant_thread"
    } else {
        "assistant_temporary"
    };

    let reservation = budget::reserve(ReservationRequest {
        actor_id: Some(user.id),
        capability: ASSISTANT_CHAT_CAPABILITY.to_owned(),
        source_type: Some(source_type.to_owned()),
        source_id: thread.as_ref().map(|thread| thread.id),
        source_revision: None,
        generation: 1,
        provider: primary.provider.as_str().to_owned(),
        model: primary.model.clone(),
        destination_kind: primary.endpoint.destination_kind().to_owned(),
        destination_label: primary.endpoint.destination_label.clone(),
        max_cost_micros,
    })
    .await?;
    let Ok(reservation) = reservation else {
        return Ok(Err(AssistantError::BudgetReached));
    };
    // From here on every way out, an error included, lets go of the reservation.
    let hold = StreamHold::new(&reservation);

    let message = message.trim().to_owned();
    let viewer = user.viewer_scope().await?;
    let context = match &thread {
        Some(thread) => live_context(viewer, thread).await?,
        None => None,
    };
    let collector: SharedCollector = Arc::new(Mutex::new(ToolRunCollector::default()));
    // ASST-B13: only administrators can open the page it is edited on, so nobody else's is sent.
    let about_user = match user.is_admin() {
        true => account::preference(&user, ABOUT_ME).await?,
        false => Value::Null,
    };

    let agent = ExecutiveAssistantAgent {
        user_id: user.id,
        user_name: user.name.clone(),
        user_person: account::person(&user).await?,
        about_user: about_user.as_str().map(str::to_owned),
        runs_workspace: user.is_admin(),
        locale,
        workspace_name: settings::text("workspace.name").await?,
        assistant_name: optional_text("ai.assistant_name").await?,
        personality: optional_text("ai.assistant_personality").await?,
        today: today()?.to_string(),
        timezone: timezone(),
        context,
        temporary_mode: thread.is_none(),
        collector: Arc::clone(&collector),
        provider: primary.target,
        model: primary.model,
        fallback: attempts.get(1).map(|attempt| attempt.target.clone()),
    };

    let user_turn = match &mut thread {
        Some(thread) => save_user_turn(thread, &message).await?,
        None => fleeting_turn(AssistantTurnRole::User, message.clone()),
    };
    let history = match &thread {
        Some(thread) => said_before(thread, &user_turn).await?,
        None => history
            .into_iter()
            .filter_map(|item| match item.role.as_str() {
                "user" => Some((AssistantTurnRole::User, item.content)),
                "assistant" => Some((AssistantTurnRole::Assistant, item.content)),
                _ => None,
            })
            .collect(),
    };
    let history = prior_messages(history);
    let start = json!({
        "user_turn": user_turn,
        "thread_title": thread.as_ref().map_or("", |thread| thread.title.as_str()),
    });

    let reply = Reply {
        user,
        thread,
        viewer,
        collector,
        pricing: primary.pricing,
        attempts,
        hold,
        text: String::new(),
        spent: Spent::default(),
    };

    let stream = EventStream::channel(async move |sender| {
        // The framework drops this closure the moment the reader stops or leaves. The reply runs beside it, so it
        // can still save what was said and settle what was spent.
        task::background(async move {
            let _ = sender.send(SseEvent::new("turn_start", HttpJson(start))).await;
            let outcome = reply.run(agent, message, history, &sender).await;
            if outcome.is_err() {
                let _ = sender
                    .send(SseEvent::new("error", HttpJson(json!({ "code": "request_failed" }))))
                    .await;
            }
            outcome
        })
    })
    .without_end_event();

    Ok(Ok(stream))
}

async fn optional_text(key: &str) -> laravel::Result<Option<String>> {
    Ok(settings::get(key)
        .await?
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned))
}

async fn live_context(
    viewer: Option<ViewerScope>,
    thread: &AssistantThread,
) -> laravel::Result<Option<AssistantContext>> {
    let (Some(kind), Some(id)) = (thread.context_entity_type.as_deref(), thread.context_entity_id) else {
        return Ok(None);
    };
    let titles = resolve_live_titles(viewer, &[AssistantCitationRef::stored(kind, id, None)]).await?;

    Ok(
        resolve_context_from_map(Some(kind), Some(id), &titles).map(|pill| AssistantContext {
            entity_type: pill.entity_type,
            id: pill.id,
            title: pill.title,
        }),
    )
}

/// Save what the reader sent. The first message names the thread.
async fn save_user_turn(thread: &mut AssistantThread, message: &str) -> laravel::Result<TurnView> {
    let title = if thread.title.trim().is_empty() {
        derive_title(message)
    } else {
        thread.title.clone()
    };
    update!(thread {
        title: title,
        last_activity_at: laravel::now(),
    })
    .await?;

    // Asked again before it was answered: the question already there stands for both, and the new answer takes the
    // place of one that broke off.
    let mut latest = AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id))
        .order_by(AssistantTurn::created_at.desc())
        .order_by(AssistantTurn::id.desc())
        .limit(2)
        .get()
        .await?
        .into_iter()
        .peekable();
    let broken_off = latest.next_if(|turn| turn.status == AssistantTurnStatus::Failed);
    if let Some(asked) = latest.next()
        && asked.role == AssistantTurnRole::User
        && asked.content == message
    {
        if let Some(broken_off) = broken_off {
            broken_off.delete().await?;
        }
        return Ok(hydrate_turn(asked, &HashMap::new()));
    }

    let turn = create!(AssistantTurn {
        thread_id: thread.id,
        role: AssistantTurnRole::User,
        content: message.to_owned(),
        status: AssistantTurnStatus::Completed,
        tool_activity: DbJson(Vec::new()),
        citations: DbJson(Vec::new()),
        meta: DbJson(json!({})),
    })
    .await?;

    Ok(hydrate_turn(turn, &HashMap::new()))
}

/// A turn of a temporary chat, which no table ever holds.
fn fleeting_turn(role: AssistantTurnRole, content: String) -> TurnView {
    TurnView {
        id: Uuid::new_v4(),
        role,
        content,
        status: AssistantTurnStatus::Completed,
        tool_activity: Vec::new(),
        citations: Vec::new(),
        visuals: Vec::new(),
        results_note: None,
        proposals: Vec::new(),
        created_at: laravel::now().into(),
    }
}

/// What was said in a thread before `asked`, stopped answers included. The AI is reminded of the turns alone, never of
/// what its tools read: it reads a record again, so access taken away holds in old chats too (`ASST-B02`).
async fn said_before(thread: &AssistantThread, asked: &TurnView) -> laravel::Result<Vec<(AssistantTurnRole, String)>> {
    let mut turns = AssistantTurn::query()
        .filter(AssistantTurn::thread_id.eq(thread.id) & AssistantTurn::id.ne(asked.id))
        .order_by(AssistantTurn::created_at.desc())
        .order_by(AssistantTurn::id.desc())
        .limit(MAX_HISTORY_MESSAGES as u64)
        .get()
        .await?;
    turns.reverse();

    Ok(turns.into_iter().map(|turn| (turn.role, turn.content)).collect())
}

/// The newest messages of a chat, oldest first, as far as there is room. Providers expect the first to be the reader's.
fn prior_messages(said: Vec<(AssistantTurnRole, String)>) -> Vec<AiMessage> {
    let mut room = MAX_HISTORY_CHARS;
    let mut kept = Vec::new();

    for (role, content) in said.into_iter().rev().take(MAX_HISTORY_MESSAGES) {
        let text: String = content.trim().chars().take(MAX_MESSAGE_CHARS).collect();
        if text.is_empty() {
            continue;
        }
        let Some(left) = room.checked_sub(text.chars().count()) else {
            break;
        };
        room = left;
        kept.push((role, text));
    }

    kept.into_iter()
        .rev()
        .skip_while(|(role, _)| *role != AssistantTurnRole::User)
        .map(|(role, text)| match role {
            AssistantTurnRole::User => AiMessage::user(text),
            _ => AiMessage::assistant(text),
        })
        .collect()
}

/// One reply on its way to the reader, saved in its thread, or nowhere when the chat is temporary.
struct Reply {
    user: User,
    thread: Option<AssistantThread>,
    viewer: Option<ViewerScope>,
    collector: SharedCollector,
    attempts: Vec<ResolvedAttempt>,
    /// The price of the model that is answering, which is the fallback's once the primary failed.
    pricing: capabilities::ModelPricing,
    hold: StreamHold,
    text: String,
    spent: Spent,
}

/// What an answer has used so far, kept to charge for one that is stopped.
#[derive(Default)]
struct Spent {
    input_tokens: u64,
    output_tokens: u64,
    /// What the next step sends: all the last one read and wrote, and what its tools found.
    next_input: Option<u64>,
    /// A step was started and has not reported its usage.
    running: bool,
}

impl Spent {
    fn finished(&mut self, step: &Step) {
        let found: usize = step
            .tool_results
            .iter()
            .map(|result| json!(result.output).to_string().chars().count())
            .sum();
        self.input_tokens += step.usage.input_tokens;
        self.output_tokens += step.usage.output_tokens;
        // Two characters count as a token, which is high for Arabic and higher for English.
        self.next_input = Some(step.usage.input_tokens + step.usage.output_tokens + found.div_ceil(2) as u64);
        self.running = false;
    }

    /// Tokens in and out, erring high: a first step counts as the longest input allowed, and any unfinished step as
    /// the longest output, because providers charge for thinking they do not show.
    fn estimate(&self) -> (u64, u64) {
        if !self.running {
            return (self.input_tokens, self.output_tokens);
        }

        (
            self.input_tokens + self.next_input.unwrap_or(MAX_CHAT_INPUT_TOKENS_RESERVE),
            self.output_tokens + MAX_CHAT_OUTPUT_TOKENS_RESERVE,
        )
    }
}

impl Reply {
    async fn run(
        mut self,
        agent: ExecutiveAssistantAgent,
        message: String,
        history: Vec<AiMessage>,
        sender: &SseSender,
    ) -> laravel::Result<()> {
        let mut events = agent.prompt(&message).messages(history).stream();
        let mut filter = LiveCitationFilter::default();
        let mut shown_steps = 0_usize;

        loop {
            let next = tokio::select! {
                biased;
                () = sender.closed() => return self.stop().await,
                next = events.next() => next,
            };
            // The provider went quiet without finishing.
            let Some(event) = next else {
                self.hold.abandon().await?;
                return self
                    .save_partial(AssistantTurnStatus::Stopped, json!({ "stopped": true }))
                    .await;
            };
            let event = match event {
                Ok(event) => event,
                Err(error) => {
                    let reason = providers::classify_provider_error(&error);
                    self.hold.fail(reason).await?;
                    self.save_partial(AssistantTurnStatus::Failed, json!({ "error_code": reason }))
                        .await?;
                    let _ = sender
                        .send(SseEvent::new("error", HttpJson(json!({ "code": reason }))))
                        .await;
                    return Ok(());
                }
            };

            // The first event means the provider has started work that it may charge for.
            self.hold.saw_output = true;

            // A send that fails is a reader who left, which the next turn of the loop sees.
            match event {
                AiEvent::StepStart { model, .. } => {
                    if let Some(attempt) = self.attempts.iter().find(|attempt| attempt.model == model) {
                        self.pricing = attempt.pricing;
                    }
                    self.spent.running = true;
                    self.hold.used_micros = Some(self.used().0);
                }
                AiEvent::StepFinish(step) => {
                    self.spent.finished(&step);
                    self.hold.used_micros = Some(self.used().0);
                }
                AiEvent::TextDelta { delta, .. } => {
                    self.text.push_str(&delta);
                    let safe = filter.push(&delta, &collector_citation_keys(&self.collector));
                    if !safe.is_empty() {
                        let _ = sender
                            .send(SseEvent::new("text_delta", HttpJson(json!({ "delta": safe }))))
                            .await;
                    }
                }
                AiEvent::ToolResult { .. } => {
                    let (steps, _) = snapshot_collector(&self.collector);
                    if steps.len() > shown_steps {
                        shown_steps = steps.len();
                        let steps = hydrate_steps(self.viewer, &steps).await?;
                        let _ = sender
                            .send(SseEvent::new("tool_activity", HttpJson(json!({ "steps": steps }))))
                            .await;
                    }
                }
                AiEvent::Finished(response) => {
                    let actual_micros = capabilities::text_cost_micros(
                        self.pricing,
                        response.usage.input_tokens,
                        response.usage.output_tokens,
                    )
                    .unwrap_or(0);
                    self.hold
                        .settle(Settlement::Completed {
                            actual_micros,
                            input_tokens: response.usage.input_tokens,
                            output_tokens: response.usage.output_tokens,
                            audio_seconds: 0,
                            attempts: 1,
                        })
                        .await?;

                    if !response.output.is_empty() {
                        self.text = response.output;
                    }
                    let turn = self.finish(&response.model).await?;
                    let _ = sender
                        .send(SseEvent::new("done", HttpJson(json!({ "turn": turn }))))
                        .await;
                    return Ok(());
                }
                _ => {}
            }
        }
    }

    /// The estimated cost so far, with the tokens in and out it stands for.
    fn used(&self) -> (u64, u64, u64) {
        let (input, output) = self.spent.estimate();
        let micros = capabilities::text_cost_micros(self.pricing, input, output).unwrap_or(0);

        (micros, input, output)
    }

    /// ASST-B04: the reader stopped or left. Charge what was used and keep what was said.
    async fn stop(mut self) -> laravel::Result<()> {
        let (micros, input, output) = self.used();
        self.hold.stop(micros, input, output).await?;

        self.save_partial(AssistantTurnStatus::Stopped, json!({ "stopped": true }))
            .await
    }

    /// The finished answer as the reader sees it, saved with its cards when the chat has a thread.
    async fn finish(mut self, model: &str) -> laravel::Result<TurnView> {
        let (steps, tool_citations) = snapshot_collector(&self.collector);
        let cleaned = sanitize_and_filter_citations(self.viewer, &self.text, &tool_citations).await?;

        let (mut view, saved_kpis) = match &mut self.thread {
            Some(thread) => {
                update!(thread {
                    last_activity_at: laravel::now()
                })
                .await?;

                let saved_kpis = save_kpis(&self.user, &cleaned.citations).await;
                let turn = create!(AssistantTurn {
                    thread_id: thread.id,
                    role: AssistantTurnRole::Assistant,
                    content: cleaned.content,
                    status: AssistantTurnStatus::Completed,
                    tool_activity: DbJson(strip_step_titles(&steps)),
                    citations: DbJson(strip_citation_titles(&cleaned.citations)),
                    meta: DbJson(json!({ "model": model, "kpis": saved_kpis })),
                })
                .await?;
                let drafts = self
                    .collector
                    .lock()
                    .map(|guard| guard.snapshot_proposals())
                    .unwrap_or_default();
                let proposals =
                    assistant_proposals::persist_draft_proposals(&self.user, thread.id, turn.id, drafts).await?;

                let mut view = hydrate_turn(turn, &HashMap::new());
                view.proposals = proposals;
                (view, saved_kpis)
            }
            None => (fleeting_turn(AssistantTurnRole::Assistant, cleaned.content), None),
        };

        view.tool_activity = hydrate_steps(self.viewer, &steps).await?;
        view.visuals = kpi_cards(
            &self.user,
            &cleaned.citations,
            saved_kpis.as_deref(),
            &mut HashMap::new(),
        )
        .await?;
        view.citations = cleaned.citations;

        Ok(view)
    }

    /// ASST-B04: keep what was said before the answer stopped or broke off.
    async fn save_partial(&self, status: AssistantTurnStatus, mut meta: Value) -> laravel::Result<()> {
        let Some(thread) = &self.thread else {
            return Ok(());
        };
        let (steps, tool_citations) = snapshot_collector(&self.collector);
        let cleaned = sanitize_and_filter_citations(self.viewer, &self.text, &tool_citations).await?;
        if cleaned.content.trim().is_empty() && (steps.is_empty() || status == AssistantTurnStatus::Failed) {
            return Ok(());
        }

        meta["kpis"] = json!(save_kpis(&self.user, &cleaned.citations).await);
        create!(AssistantTurn {
            thread_id: thread.id,
            role: AssistantTurnRole::Assistant,
            content: cleaned.content,
            status: status,
            tool_activity: DbJson(strip_step_titles(&steps)),
            citations: DbJson(strip_citation_titles(&cleaned.citations)),
            meta: DbJson(meta),
        })
        .await?;

        Ok(())
    }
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
        results_note: None,
        proposals: Vec::new(),
        created_at: turn.created_at,
    }
}

const MAX_VISUAL_CARDS: usize = 6;

/// ASST-B07: only a KPI has a card; every other cited record is a link in the text.
fn cited_kpis(citations: &[AssistantCitationRef]) -> Vec<&AssistantCitationRef> {
    let mut seen = HashSet::new();

    citations
        .iter()
        .filter(|citation| citation.entity_type == "kpi" && seen.insert(citation.id))
        .take(MAX_VISUAL_CARDS)
        .collect()
}

async fn standing_of(user: &User, id: Uuid) -> laravel::Result<Option<KpiStanding>> {
    let detail = kpis::open_record(user, Some(id)).await?;

    Ok(detail.map(|detail| KpiStanding {
        status: detail.row.meta.status,
        achievement: detail.row.meta.achievement,
    }))
}

/// ASST-B11: how the cited KPIs stand now, to be saved with the answer. An answer is never lost for its cards, so a
/// failure is reported and the answer is saved without them.
async fn save_kpis(user: &User, citations: &[AssistantCitationRef]) -> Option<Vec<SavedKpi>> {
    let mut saved = Vec::new();

    for citation in cited_kpis(citations) {
        match standing_of(user, citation.id).await {
            Ok(Some(standing)) => saved.push(SavedKpi {
                id: citation.id,
                standing,
            }),
            Ok(None) => {}
            Err(error) => {
                laravel::report(error);
                return None;
            }
        }
    }

    Some(saved)
}

/// ASST-B11: the cards as the answer saved them, each saying what it reads now when that differs. Without saved
/// figures they show today's. `live` keeps each KPI's reading for the next answer that cites it.
async fn kpi_cards(
    user: &User,
    citations: &[AssistantCitationRef],
    saved: Option<&[SavedKpi]>,
    live: &mut HashMap<Uuid, Option<KpiStanding>>,
) -> laravel::Result<Vec<VisualCard>> {
    let mut cards = Vec::new();

    for citation in cited_kpis(citations) {
        let current = match live.get(&citation.id) {
            Some(standing) => *standing,
            None => {
                let standing = standing_of(user, citation.id).await?;
                live.insert(citation.id, standing);
                standing
            }
        };
        // A KPI the reader can no longer open takes its saved figures with it.
        let Some(current) = current else {
            continue;
        };
        let standing = match saved {
            Some(saved) => match saved.iter().find(|kpi| kpi.id == citation.id) {
                Some(kpi) => kpi.standing,
                None => continue,
            },
            None => current,
        };

        cards.push(VisualCard::Kpi {
            id: citation.id,
            title: citation.title.clone(),
            standing,
            now: (!standing.reads_as(current)).then_some(current),
        });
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_b04_a_stopped_step_counts_what_the_tools_found_and_the_longest_output() {
        let mut spent = Spent {
            running: true,
            ..Spent::default()
        };
        assert_eq!(
            spent.estimate(),
            (MAX_CHAT_INPUT_TOKENS_RESERVE, MAX_CHAT_OUTPUT_TOKENS_RESERVE)
        );

        let step: Step = serde_json::from_value(json!({
            "number": 0, "provider": "openai", "model": "m", "text": "", "finish_reason": "tool_calls",
            "usage": { "input_tokens": 1_000, "output_tokens": 50 },
            "tool_results": [{
                "id": "1", "name": "tasks_list", "arguments": {},
                "output": { "kind": "text", "value": "x".repeat(4_000) },
            }],
        }))
        .unwrap();
        let found = json!(step.tool_results[0].output).to_string().len().div_ceil(2) as u64;
        assert!(found >= 2_000);

        spent.finished(&step);
        assert_eq!(spent.estimate(), (1_000, 50));

        spent.running = true;
        assert_eq!(
            spent.estimate(),
            (1_000 + 1_000 + 50 + found, 50 + MAX_CHAT_OUTPUT_TOKENS_RESERVE)
        );
    }
}
