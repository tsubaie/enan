mod refine;

use std::collections::{HashMap, HashSet};

use laravel::ai;
use laravel::db::{self, IntoExpr, Vector};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::task;
use serde::{Deserialize, Serialize};

use crate::actions::{ai_settings, settings};
use crate::ai::budget::{self, ReservationRequest, Settlement};
use crate::ai::capabilities::{self, EMBEDDING_DIMENSIONS};
use crate::ai::providers;
use crate::models::{
    AiProviderKind, AiSlot, Committee, CommitteeDecision, CommitteePolicy, DecisionStatus, Kpi, KpiPolicy, Note,
    NotePolicy, Person, PersonPolicy, Task, TaskPolicy, TaskStatus, User, ViewerScope,
};
use crate::support::embeddings::{embedding_profile, estimate_worst_case_tokens};
use crate::support::pgvector;
use crate::support::search::normalize;

pub const MIN_QUERY_LENGTH: usize = 2;
pub const MIN_SEMANTIC_QUERY_LENGTH: usize = 3;
pub const PER_MODULE_LIMIT: u64 = 5;
pub const CANDIDATE_POOL_LIMIT: u64 = 15;
pub const DEFAULT_LIMIT: usize = 20;
const RRF_K: f64 = 60.0;
// SEARCH-B15: adding a row needs stronger evidence than reinforcing a keyword match.
const SEMANTIC_ONLY_LIMIT: usize = 5;
const SEMANTIC_ONLY_MARGIN: f64 = 0.02;
const SEMANTIC_RELATIVE_BAND: f64 = 0.10;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    #[default]
    Hybrid,
    Keyword,
    Semantic,
}

#[laravel::query]
pub struct SearchQuery {
    #[validate(max_length(200))]
    pub q: Option<String>,
    #[validate(min_value(1), max_value(20))]
    pub limit: Option<usize>,
    pub mode: Option<SearchMode>,
}

impl SearchQuery {
    pub async fn run(&self, user: &User) -> laravel::Result<SearchResult> {
        let query = self.q.as_deref().unwrap_or_default();

        search_with_mode(
            user,
            query,
            self.limit.unwrap_or(DEFAULT_LIMIT),
            self.mode.unwrap_or(SearchMode::Hybrid),
        )
        .await
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub module: &'static str,
    pub id: Uuid,
    pub title: String,
    pub subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub related: bool,
    pub href: String,
    /// `0` when the normalized title/name starts with the query, `1` for a match anywhere else.
    pub rank: u8,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct SearchResult {
    pub hits: Vec<Hit>,
    pub unavailable: Vec<&'static str>,
}

#[derive(Debug, Clone)]
struct QueryEmbedding {
    vector: Vector,
    profile: String,
    max_distance: f64,
    duplicate_max_distance: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RelatedTask {
    pub id: Uuid,
    pub title: String,
    pub status: TaskStatus,
    pub due_date: Option<String>,
    pub similarity: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RelatedNote {
    pub id: Uuid,
    pub title: String,
    pub note_date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    pub similarity: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RelatedDecision {
    pub id: Uuid,
    pub committee_id: Uuid,
    pub committee_name: String,
    pub reference_code: String,
    pub title: String,
    pub decision_date: String,
    pub status: DecisionStatus,
    pub similarity: f64,
}

/// Internal semantic hit carrying its cosine distance for accurate cross-entity & cross-module ranking.
#[derive(Debug, Clone)]
struct SemanticHit {
    hit: Hit,
    distance: f64,
}

/// Per-module candidate pools returned before global relative-distance filtering and RRF fusion.
#[derive(Debug, Default)]
struct ModuleCandidates {
    lexical: Vec<Hit>,
    semantic: Vec<SemanticHit>,
}

#[derive(Debug, db::FromRow)]
struct RankedIdRow {
    id: Uuid,
    distance: f64,
}

/// Calibrated cosine-similarity floor per embedding provider/model family (#187 Stage 4).
/// Gemini models sit much higher in cosine space (unrelated text often scores ~0.55-0.60),
/// while OpenAI text-embedding-3 models sit lower (~0.20-0.30 for unrelated text).
pub fn min_similarity_for(provider: AiProviderKind, model: &str) -> f64 {
    let lower = model.to_ascii_lowercase();
    match provider {
        AiProviderKind::Gemini => 0.62,
        AiProviderKind::Openai => 0.35,
        AiProviderKind::Openrouter if lower.contains("gemini") => 0.62,
        AiProviderKind::Openrouter if lower.contains("openai/") || lower.contains("text-embedding-3") => 0.35,
        AiProviderKind::Ollama | AiProviderKind::OpenaiCompatible => 0.42,
        _ => 0.40,
    }
}

/// Stricter cosine-similarity floor for flagging likely duplicate tasks and decisions in AI planning.
pub fn duplicate_min_similarity_for(provider: AiProviderKind, model: &str) -> f64 {
    let lower = model.to_ascii_lowercase();
    match provider {
        AiProviderKind::Gemini => 0.78,
        AiProviderKind::Openai => 0.68,
        AiProviderKind::Openrouter if lower.contains("gemini") => 0.78,
        AiProviderKind::Openrouter if lower.contains("openai/") || lower.contains("text-embedding-3") => 0.68,
        AiProviderKind::Ollama | AiProviderKind::OpenaiCompatible => 0.72,
        _ => 0.72,
    }
}

// Mixed-script phrases and identifiers have no single source language.
fn arabic_script(text: &str) -> Option<bool> {
    let arabic = text.chars().any(|c| ('ء'..='ي').contains(&c) && c.is_alphabetic());
    let latin = text.chars().any(|c| c.is_ascii_alphabetic());
    (arabic != latin).then_some(arabic)
}

/// SEARCH-B15, B21: reserve one cross-script candidate before a single language fills the shortlist.
fn select_semantic_hits(groups: &mut [(usize, ModuleCandidates)], max_distance: f64, phrase: &str) -> Option<Uuid> {
    let best = groups
        .iter()
        .flat_map(|(_, candidates)| &candidates.semantic)
        .map(|item| item.distance)
        .fold(max_distance, f64::min);
    let cutoff = (best + SEMANTIC_RELATIVE_BAND).min(max_distance - SEMANTIC_ONLY_MARGIN);
    let other_script = arabic_script(phrase).map(|arabic| !arabic);
    let mut suggestions = Vec::new();
    for (module, candidates) in groups.iter() {
        for item in &candidates.semantic {
            if item.distance <= best + SEMANTIC_RELATIVE_BAND
                && !candidates.lexical.iter().any(|hit| hit.id == item.hit.id)
            {
                suggestions.push((*module, item));
            }
        }
    }

    // SEARCH-B16: a dense cluster in one module can otherwise consume the entire shortlist.
    suggestions.sort_by(|(_, a), (_, b)| a.distance.total_cmp(&b.distance));
    let bilingual = other_script.and_then(|script| {
        suggestions
            .iter()
            .find(|(_, item)| best <= cutoff && arabic_script(&item.hit.title) == Some(script))
            .map(|(_, item)| item.hit.id)
    });
    let mut seen = HashSet::new();
    let mut represented = HashSet::new();
    let mut ids = Vec::new();
    let mut remaining = Vec::new();
    for (module, item) in suggestions {
        if item.distance > cutoff && Some(item.hit.id) != bilingual {
            continue;
        }
        if !seen.insert((module, item.hit.title.as_str(), item.distance.to_bits())) {
            continue;
        }
        let key = (module, item.hit.id);
        if represented.insert(module) {
            ids.push(key);
        } else {
            remaining.push(key);
        }
    }
    ids.extend(remaining);
    if let Some(index) = ids.iter().position(|(_, id)| Some(*id) == bilingual) {
        ids[..=index].rotate_right(1);
    }
    ids.truncate(SEMANTIC_ONLY_LIMIT);

    for (module, candidates) in groups {
        candidates.semantic.retain(|item| {
            ids.contains(&(*module, item.hit.id))
                || (item.distance <= best + SEMANTIC_RELATIVE_BAND
                    && candidates.lexical.iter().any(|hit| hit.id == item.hit.id))
        });
    }
    bilingual
}

/// SEARCH-B01..B06, SEARCH-B14: workspace-wide hybrid search across all five modules.
pub async fn search(user: &User, query: &str, limit: usize) -> laravel::Result<SearchResult> {
    search_with_mode(user, query, limit, SearchMode::Hybrid).await
}

/// Workspace-wide search with explicit mode (`hybrid`, `keyword`, or `semantic`).
pub async fn search_with_mode(
    user: &User,
    query: &str,
    limit: usize,
    mode: SearchMode,
) -> laravel::Result<SearchResult> {
    let normalized = normalize(query);
    let phrase = normalized.trim();

    if phrase.chars().count() < MIN_QUERY_LENGTH || limit == 0 {
        return Ok(SearchResult::default());
    }

    let viewer = user.viewer_scope().await?;
    let query_embedding = if mode != SearchMode::Keyword && phrase.chars().count() >= MIN_SEMANTIC_QUERY_LENGTH {
        // Normalize case and Arabic diacritics before caching so equivalent queries share the 24h cache.
        match embed_search_query(user, phrase).await {
            Ok(embedded) => embedded,
            Err(_) => {
                // SEARCH-B14: never fail GET /search or mark modules unavailable on semantic setup error.
                tracing::warn!("Semantic query embedding failed; falling back to lexical search");
                None
            }
        }
    } else {
        None
    };

    if mode == SearchMode::Semantic && query_embedding.is_none() {
        return Ok(SearchResult::default());
    }

    let run_lexical = mode != SearchMode::Semantic;
    let semantic = query_embedding.as_ref();

    let refinement = if semantic.is_some() && mode == SearchMode::Hybrid {
        refine::Refinement::expand(user, viewer, phrase)
            .await
            .unwrap_or_default()
    } else {
        None
    };
    let broad = semantic.filter(|_| refinement.is_some()).map(|query| QueryEmbedding {
        max_distance: 2.0,
        ..query.clone()
    });
    let (mut ready, unavailable) =
        collect_candidates(user, viewer, phrase, run_lexical, broad.as_ref().or(semantic)).await;
    if let Some(plan) = refinement {
        let mut expanded = Vec::new();
        for term in &plan.terms {
            let (translated, _) = collect_candidates(user, viewer, term, true, None).await;
            expanded.extend(merge_hits(
                translated.into_iter().map(|(_, group)| group.lexical).collect(),
                9,
            ));
        }
        if let Ok(Some(related)) = plan.rank(user, phrase, &ready, expanded).await {
            let mut hits = merge_hits(
                ready
                    .into_iter()
                    .map(|(_, group)| group.lexical.into_iter().take(PER_MODULE_LIMIT as usize).collect())
                    .collect(),
                limit.min(DEFAULT_LIMIT),
            );
            for hit in related {
                if hits.len() >= limit.min(DEFAULT_LIMIT) {
                    break;
                }
                if hits.iter().filter(|existing| existing.module == hit.module).count() < PER_MODULE_LIMIT as usize {
                    hits.push(hit);
                }
            }
            return Ok(SearchResult { hits, unavailable });
        }
    }

    let bilingual = if let Some(query) = semantic {
        for (_, group) in &mut ready {
            group.semantic.retain(|item| item.distance <= query.max_distance);
            for item in &mut group.semantic {
                item.hit.related = !group.lexical.iter().any(|hit| hit.id == item.hit.id);
            }
        }
        select_semantic_hits(&mut ready, query.max_distance, phrase)
    } else {
        None
    };

    struct RankedModuleGroup {
        order_idx: usize,
        has_prefix: bool,
        has_lexical: bool,
        best_distance: f64,
        hits: Vec<Hit>,
    }

    let mut ranked_groups: Vec<RankedModuleGroup> = ready
        .into_iter()
        .filter_map(|(order_idx, candidates)| {
            let has_prefix = candidates.lexical.iter().any(|h| h.rank == 0);
            let has_lexical = !candidates.lexical.is_empty();
            let best_distance = candidates
                .semantic
                .iter()
                .map(|s| s.distance)
                .min_by(f64::total_cmp)
                .unwrap_or(f64::INFINITY);

            let semantic_hits: Vec<Hit> = candidates.semantic.into_iter().map(|s| s.hit).collect();
            let fused = fuse_module_hits(candidates.lexical, semantic_hits, PER_MODULE_LIMIT as usize);
            if fused.is_empty() {
                return None;
            }

            Some(RankedModuleGroup {
                order_idx,
                has_prefix,
                has_lexical,
                best_distance,
                hits: fused,
            })
        })
        .collect();

    // Order modules by match strength when semantic hits are present so the module containing the
    // strongest meaning match (e.g. KPIs for "customer satisfaction") surfaces first in `⌘K`,
    // while pure lexical searches preserve their deterministic module order (SEARCH-B03).
    if semantic.is_some() {
        ranked_groups.sort_by(|a, b| {
            b.has_prefix
                .cmp(&a.has_prefix)
                .then_with(|| b.has_lexical.cmp(&a.has_lexical))
                .then_with(|| a.best_distance.total_cmp(&b.best_distance))
                .then_with(|| a.order_idx.cmp(&b.order_idx))
        });
    }

    let groups: Vec<Vec<Hit>> = ranked_groups.into_iter().map(|group| group.hits).collect();

    let mut hits = merge_hits(groups, limit.min(DEFAULT_LIMIT));
    if let Some(id) = bilingual
        && let Some(index) = hits.iter().position(|hit| hit.related && hit.id == id)
        && let Some((third, _)) = hits[..index].iter().enumerate().filter(|(_, hit)| hit.related).nth(2)
    {
        hits.swap(third, index);
    }
    Ok(SearchResult { hits, unavailable })
}

async fn collect_candidates(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
) -> (Vec<(usize, ModuleCandidates)>, Vec<&'static str>) {
    let (tasks, notes, people, committees, kpis) = task::join!(
        search_tasks(user, viewer, phrase, run_lexical, semantic),
        search_notes(user, viewer, phrase, run_lexical, semantic),
        search_people(user, phrase, run_lexical, semantic),
        search_committees(user, viewer, phrase, run_lexical, semantic),
        search_kpis(user, viewer, phrase, run_lexical, semantic),
    );

    let results: [(&'static str, laravel::Result<ModuleCandidates>); 5] = [
        ("tasks", tasks),
        ("notes", notes),
        ("people", people),
        ("committees", committees),
        ("kpis", kpis),
    ];

    let mut ready: Vec<(usize, ModuleCandidates)> = Vec::with_capacity(results.len());
    let mut unavailable = Vec::new();

    for (order_idx, (module, result)) in results.into_iter().enumerate() {
        match result {
            Ok(candidates) => ready.push((order_idx, candidates)),
            Err(_) => {
                tracing::warn!(module, "global search provider failed");
                unavailable.push(module);
            }
        }
    }

    (ready, unavailable)
}

async fn resolve_semantic_slot(user: &User) -> laravel::Result<Option<providers::ResolvedAttempt>> {
    let policy = providers::live_policy().await?;
    if !policy.enabled {
        return Ok(None);
    }

    let semantic_enabled = settings::get("ai.semantic_search_enabled")
        .await?
        .as_bool()
        .unwrap_or(false);
    if !semantic_enabled {
        return Ok(None);
    }

    // AI-B14: members outside the allowed AI access list never trigger outbound embedding calls.
    if !providers::allows(user).await? {
        return Ok(None);
    }

    let conn = db::default_connection()?;
    let pg = pgvector::status_on(&conn).await?;
    if !pg.enabled || !pgvector::embedding_tables_ready_on(&conn).await? {
        return Ok(None);
    }

    let Ok(attempt) = providers::resolve_slot(AiSlot::EmbeddingPrimary, policy.local_only).await? else {
        return Ok(None);
    };

    let approved = settings::get("ai.semantic_approved_destination")
        .await?
        .as_str()
        .map(str::to_owned);
    let expected =
        ai_settings::semantic_approval_target(attempt.provider, &attempt.endpoint.canonical_url, &attempt.model);
    if approved.as_deref() != Some(expected.as_str()) {
        return Ok(None);
    }

    Ok(Some(attempt))
}

/// AI-B16: passages from other notes go to a text model only when an administrator approved that model.
pub async fn note_passage_approval(attempt: &providers::ResolvedAttempt) -> laravel::Result<Option<String>> {
    let key = ai_settings::refinement_key(attempt);
    let approved = settings::get("ai.search_text_approval").await?;
    Ok((approved.as_str() == Some(key.as_str())).then_some(key))
}

/// Cheap live check whether semantic retrieval is currently active and permitted for `user`.
pub async fn semantic_search_available_for(user: &User) -> laravel::Result<bool> {
    Box::pin(async move { Ok(resolve_semantic_slot(user).await?.is_some()) }).await
}

/// Reserve budget (`embedding_search`), check all live governance gates (`AI-B01`, `AI-B03`, `AI-B04`,
/// `AI-B14`, `AI-B15`), and embed the search query with 24-hour caching and a 2-second timeout.
/// Silently returns `Ok(None)` when disabled, disallowed, unapproved, over budget, or timed out.
async fn embed_search_query(user: &User, query_text: &str) -> laravel::Result<Option<QueryEmbedding>> {
    let Some(attempt) = resolve_semantic_slot(user).await? else {
        return Ok(None);
    };

    let worst_case_tokens = estimate_worst_case_tokens(query_text);
    let max_cost_micros = capabilities::embedding_cost_micros(attempt.pricing, worst_case_tokens);

    let reservation = match budget::reserve(ReservationRequest {
        actor_id: Some(user.id),
        capability: "embedding_search".to_owned(),
        source_type: Some("search_query".to_owned()),
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: attempt.provider.as_str().to_owned(),
        model: attempt.model.clone(),
        destination_kind: attempt.endpoint.destination_kind().to_owned(),
        destination_label: attempt.endpoint.destination_label.clone(),
        max_cost_micros,
    })
    .await?
    {
        Ok(reservation) => reservation,
        Err(refusal) => {
            tracing::warn!(
                reason = refusal.code(),
                "Semantic search query refused by budget; falling back to lexical search"
            );
            return Ok(None);
        }
    };

    let mut request = ai::embed(query_text)
        .provider(attempt.target)
        .model(attempt.model.as_str())
        .for_query()
        .cache_for(24.hours())
        .timeout(2.seconds());
    if capabilities::supports_dimension_truncation(attempt.provider) {
        request = request.dimensions(EMBEDDING_DIMENSIONS);
    }

    let response = match request.await {
        Ok(response) => response,
        Err(error) => {
            let reason = providers::classify_provider_error(&error);
            if reason == "timeout" {
                budget::settle(
                    reservation.run_id,
                    Settlement::Uncertain {
                        held_micros: reservation.reserved_micros,
                        attempts: 1,
                        error_code: reason,
                    },
                )
                .await?;
            } else {
                budget::settle(
                    reservation.run_id,
                    Settlement::Failed {
                        actual_micros: 0,
                        input_tokens: 0,
                        output_tokens: 0,
                        audio_seconds: 0,
                        attempts: 1,
                        error_code: reason,
                    },
                )
                .await?;
            }
            tracing::warn!(run_id = %reservation.run_id, reason, "Semantic search query failed; falling back to lexical");
            return Ok(None);
        }
    };

    let input_tokens = if response.cached {
        0
    } else {
        response.usage.input_tokens
    };
    let actual_micros = if response.cached {
        0
    } else {
        capabilities::embedding_cost_micros(attempt.pricing, input_tokens).unwrap_or(0)
    };

    if response.embedding.as_slice().len() != EMBEDDING_DIMENSIONS as usize {
        budget::settle(
            reservation.run_id,
            Settlement::Failed {
                actual_micros,
                input_tokens,
                output_tokens: 0,
                audio_seconds: 0,
                attempts: 1,
                error_code: "dimension_mismatch",
            },
        )
        .await?;
        return Ok(None);
    }

    budget::settle(
        reservation.run_id,
        Settlement::Completed {
            actual_micros,
            input_tokens,
            output_tokens: 0,
            audio_seconds: 0,
            attempts: 1,
        },
    )
    .await?;

    let profile = embedding_profile(attempt.provider, &attempt.model);
    let min_sim = min_similarity_for(attempt.provider, &attempt.model);
    let dup_min_sim = duplicate_min_similarity_for(attempt.provider, &attempt.model);
    Ok(Some(QueryEmbedding {
        vector: Vector::from(response.embedding.into_vec()),
        profile,
        max_distance: (1.0 - min_sim).clamp(0.0, 2.0),
        duplicate_max_distance: (1.0 - dup_min_sim).clamp(0.0, 2.0),
    }))
}

fn similarity_score(distance: f64) -> f64 {
    ((1.0 - distance).clamp(0.0, 1.0) * 100.0).round() / 100.0
}

/// Viewer-scoped semantic task lookup for AI agents and duplicate detection (#187 Stage 5).
pub async fn find_related_tasks(
    user: &User,
    viewer: Option<ViewerScope>,
    query: &str,
    open_only: bool,
    duplicate_only: bool,
    limit: u64,
) -> laravel::Result<Vec<RelatedTask>> {
    let normalized = normalize(query);
    let phrase = normalized.trim();
    if phrase.chars().count() < MIN_SEMANTIC_QUERY_LENGTH || limit == 0 {
        return Ok(Vec::new());
    }
    if !user.can(TaskPolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let Some(q) = embed_search_query(user, phrase).await.ok().flatten() else {
        return Ok(Vec::new());
    };
    let max_distance = if duplicate_only {
        q.duplicate_max_distance
    } else {
        q.max_distance
    };

    let distance = db::col("task_embeddings.embedding").cosine_distance(&q.vector);
    let mut query_builder = db::table("tasks")
        .join(
            "task_embeddings",
            db::col("task_embeddings.task_id").eq(Task::id)
                & db::col("task_embeddings.embedding_profile").eq(q.profile.as_str()),
        )
        .select((db::col("tasks.id").alias("id"), distance.clone().alias("distance")))
        .filter(Task::live())
        .filter(Task::directly_visible_to(viewer))
        .filter(distance.clone().le(max_distance));
    if open_only {
        query_builder = query_builder.filter(Task::open());
    }

    let mut ranked: Vec<RankedIdRow> = query_builder
        .order_by(distance)
        .order_by(Task::updated_at.desc())
        .order_by(Task::id.desc())
        .limit(limit)
        .get()
        .await?;

    if ranked.is_empty() {
        return Ok(Vec::new());
    }
    if !duplicate_only {
        let cutoff = ranked[0].distance + SEMANTIC_RELATIVE_BAND;
        ranked.retain(|row| row.distance <= cutoff);
    }

    let ids: Vec<Uuid> = ranked.iter().map(|row| row.id).collect();
    let mut hydrate = Task::query()
        .filter(Task::id.is_in(&ids) & Task::live())
        .filter(Task::directly_visible_to(viewer));
    if open_only {
        hydrate = hydrate.filter(Task::open());
    }
    let mut by_id: HashMap<Uuid, Task> = hydrate.get().await?.into_iter().map(|task| (task.id, task)).collect();

    Ok(ranked
        .into_iter()
        .filter_map(|row| {
            by_id.remove(&row.id).map(|task| RelatedTask {
                id: task.id,
                title: task.title,
                status: task.status,
                due_date: task.due_date.map(|date| date.to_string()),
                similarity: similarity_score(row.distance),
            })
        })
        .collect())
}

/// Viewer-scoped semantic note lookup for AI agents (#187 Stage 5).
pub async fn find_related_notes(
    user: &User,
    viewer: Option<ViewerScope>,
    query: &str,
    exclude_note_id: Option<Uuid>,
    limit: u64,
) -> laravel::Result<Vec<RelatedNote>> {
    let normalized = normalize(query);
    let phrase = normalized.trim();
    if phrase.chars().count() < MIN_SEMANTIC_QUERY_LENGTH || limit == 0 {
        return Ok(Vec::new());
    }
    if !user.can(NotePolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let Some(q) = embed_search_query(user, phrase).await.ok().flatten() else {
        return Ok(Vec::new());
    };
    let notes_profile = crate::support::embeddings::note_profile(&q.profile);
    let profiles = [q.profile.as_str(), notes_profile.as_str()];
    let distance = db::col("note_chunks.embedding").cosine_distance(&q.vector);
    let min_distance = distance.clone().min();

    let mut query_builder = db::table("notes")
        .join(
            "note_chunks",
            db::col("note_chunks.note_id").eq(Note::id) & db::col("note_chunks.embedding_profile").is_in(profiles),
        )
        .select((db::col("notes.id").alias("id"), min_distance.clone().alias("distance")))
        .filter(Note::live())
        .filter(Note::visible_to(viewer))
        .filter(distance.le(q.max_distance));
    if let Some(excluded) = exclude_note_id {
        query_builder = query_builder.filter(Note::id.ne(excluded));
    }

    let mut ranked: Vec<RankedIdRow> = query_builder
        .group_by([Note::id])
        .order_by(min_distance)
        .order_by(Note::id.desc())
        .limit(limit)
        .get()
        .await?;

    if ranked.is_empty() {
        return Ok(Vec::new());
    }
    let cutoff = ranked[0].distance + SEMANTIC_RELATIVE_BAND;
    ranked.retain(|row| row.distance <= cutoff);

    let ids: Vec<Uuid> = ranked.iter().map(|row| row.id).collect();
    #[derive(db::FromRow)]
    struct Span {
        note_id: Uuid,
        char_start: i32,
        char_end: i32,
    }
    let spans: Vec<Span> = db::table("note_chunks")
        .select((db::col("note_id"), db::col("char_start"), db::col("char_end")))
        .filter(db::col("embedding_profile").is_in(profiles))
        .filter(db::col("note_id").is_in(&ids))
        .order_by(db::col("embedding").cosine_distance(&q.vector))
        .order_by(db::col("chunk_index"))
        .get()
        .await?;
    let mut nearest = HashMap::new();
    for span in spans {
        nearest.entry(span.note_id).or_insert(span);
    }

    let mut by_id: HashMap<Uuid, Note> = Note::query()
        .filter(Note::id.is_in(&ids) & Note::live())
        .filter(Note::visible_to(viewer))
        .get()
        .await?
        .into_iter()
        .map(|note| (note.id, note))
        .collect();

    Ok(ranked
        .into_iter()
        .filter_map(|row| {
            by_id.remove(&row.id).map(|note| {
                let chunk_text = match (nearest.get(&row.id), note.content.as_deref()) {
                    (Some(span), Some(content)) => Some(
                        content
                            .chars()
                            .skip(span.char_start.max(0) as usize)
                            .take(span.char_end.saturating_sub(span.char_start.max(0)).max(0) as usize)
                            .collect::<String>(),
                    ),
                    _ => note.content.clone(),
                };
                RelatedNote {
                    id: note.id,
                    title: note.title,
                    note_date: note.note_date.to_string(),
                    excerpt: passage(chunk_text.as_deref(), phrase, true),
                    similarity: similarity_score(row.distance),
                }
            })
        })
        .collect())
}

/// Viewer-scoped semantic committee decision lookup for AI agents and duplicate detection (#187 Stage 5).
pub async fn find_related_decisions(
    user: &User,
    viewer: Option<ViewerScope>,
    query: &str,
    committee_id: Option<Uuid>,
    duplicate_only: bool,
    limit: u64,
) -> laravel::Result<Vec<RelatedDecision>> {
    let normalized = normalize(query);
    let phrase = normalized.trim();
    if phrase.chars().count() < MIN_SEMANTIC_QUERY_LENGTH || limit == 0 {
        return Ok(Vec::new());
    }
    if !user.can(CommitteePolicy::view_any, ()).await? {
        return Ok(Vec::new());
    }

    let Some(q) = embed_search_query(user, phrase).await.ok().flatten() else {
        return Ok(Vec::new());
    };
    let max_distance = if duplicate_only {
        q.duplicate_max_distance
    } else {
        q.max_distance
    };

    let distance = db::col("committee_decision_embeddings.embedding").cosine_distance(&q.vector);
    let mut query_builder = db::table("committee_decisions")
        .join(
            "committee_decision_embeddings",
            db::col("committee_decision_embeddings.committee_decision_id").eq(CommitteeDecision::id)
                & db::col("committee_decision_embeddings.embedding_profile").eq(q.profile.as_str()),
        )
        .join(
            "committees",
            Committee::id.eq(CommitteeDecision::committee_id) & Committee::live(),
        )
        .select((
            db::col("committee_decisions.id").alias("id"),
            distance.clone().alias("distance"),
        ))
        .filter(CommitteeDecision::live())
        .filter(Committee::visible_to(viewer))
        .filter(distance.clone().le(max_distance));
    if let Some(cid) = committee_id {
        query_builder = query_builder.filter(CommitteeDecision::committee_id.eq(cid));
    }

    let mut ranked: Vec<RankedIdRow> = query_builder
        .order_by(distance)
        .order_by(CommitteeDecision::decision_date.desc())
        .order_by(CommitteeDecision::id.desc())
        .limit(limit)
        .get()
        .await?;

    if ranked.is_empty() {
        return Ok(Vec::new());
    }
    if !duplicate_only {
        let cutoff = ranked[0].distance + SEMANTIC_RELATIVE_BAND;
        ranked.retain(|row| row.distance <= cutoff);
    }

    let ids: Vec<Uuid> = ranked.iter().map(|row| row.id).collect();
    let mut by_id: HashMap<Uuid, CommitteeDecision> = CommitteeDecision::query()
        .filter(CommitteeDecision::id.is_in(&ids) & CommitteeDecision::live())
        .with_required_where(
            CommitteeDecision::committee,
            db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
        )
        .get()
        .await?
        .into_iter()
        .map(|decision| (decision.id, decision))
        .collect();

    Ok(ranked
        .into_iter()
        .filter_map(|row| {
            by_id.remove(&row.id).map(|decision| RelatedDecision {
                id: decision.id,
                committee_id: decision.committee_id,
                committee_name: decision.committee.name.clone(),
                reference_code: decision.reference_code,
                title: decision.title,
                decision_date: decision.decision_date.to_string(),
                status: decision.status,
                similarity: similarity_score(row.distance),
            })
        })
        .collect())
}

/// Fuse a module's lexical and semantic candidate pools using Reciprocal Rank Fusion (RRF),
/// keeping exact title/name/reference-code prefix hits (`rank == 0`) pinned first within the module.
pub fn fuse_module_hits(lexical: Vec<Hit>, semantic: Vec<Hit>, cap: usize) -> Vec<Hit> {
    if semantic.is_empty() {
        return lexical.into_iter().take(cap).collect();
    }
    if lexical.is_empty() {
        return semantic.into_iter().take(cap).collect();
    }

    struct Entry {
        hit: Hit,
        score: f64,
        lexical_pos: usize,
        semantic_pos: usize,
    }

    let mut by_id: HashMap<Uuid, Entry> = HashMap::with_capacity(lexical.len() + semantic.len());

    for (idx, hit) in lexical.into_iter().enumerate() {
        let rrf = 1.0 / (RRF_K + (idx as f64) + 1.0);
        by_id.insert(
            hit.id,
            Entry {
                hit,
                score: rrf,
                lexical_pos: idx,
                semantic_pos: usize::MAX,
            },
        );
    }

    for (idx, hit) in semantic.into_iter().enumerate() {
        let rrf = 1.0 / (RRF_K + (idx as f64) + 1.0);
        if let Some(existing) = by_id.get_mut(&hit.id) {
            existing.score += rrf;
            existing.semantic_pos = existing.semantic_pos.min(idx);
        } else {
            by_id.insert(
                hit.id,
                Entry {
                    hit,
                    score: rrf,
                    lexical_pos: usize::MAX,
                    semantic_pos: idx,
                },
            );
        }
    }

    let mut entries: Vec<Entry> = by_id.into_values().collect();
    entries.sort_by(|a, b| {
        a.hit
            .rank
            .cmp(&b.hit.rank)
            .then_with(|| b.score.total_cmp(&a.score))
            .then_with(|| a.lexical_pos.cmp(&b.lexical_pos))
            .then_with(|| a.semantic_pos.cmp(&b.semantic_pos))
    });

    entries.into_iter().take(cap).map(|entry| entry.hit).collect()
}

/// SEARCH-B03: sorts each module's hits by prefix-first rank, then interleaves round-robin across
/// modules so every matching module is represented without inventing a cross-module score.
pub fn merge_hits(groups: Vec<Vec<Hit>>, limit: usize) -> Vec<Hit> {
    let queues: Vec<Vec<Hit>> = groups
        .into_iter()
        .filter(|group| !group.is_empty())
        .map(|mut group| {
            group.sort_by_key(|hit| hit.rank);
            group
        })
        .collect();

    let mut merged = Vec::with_capacity(limit.min(queues.iter().map(Vec::len).sum()));

    for round in 0.. {
        let before = merged.len();

        for queue in &queues {
            if let Some(hit) = queue.get(round) {
                merged.push(hit.clone());
                if merged.len() == limit {
                    return merged;
                }
            }
        }

        if merged.len() == before {
            break;
        }
    }

    merged
}

fn passage(content: Option<&str>, phrase: &str, include_context: bool) -> Option<String> {
    let plain = crate::support::markdown::plain_text(content?);
    let text = plain.trim();
    if text.is_empty() {
        return None;
    }
    let normalized = normalize(text);
    let position = normalized.find(phrase).map(|byte| normalized[..byte].chars().count());
    if position.is_none() && !include_context {
        return None;
    }
    let start = position.unwrap_or_default().saturating_sub(35);
    let excerpt = text.chars().skip(start).take(220).collect::<String>();
    Some(format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        excerpt.trim(),
        if text.chars().nth(start + 220).is_some() {
            "…"
        } else {
            ""
        }
    ))
}

fn task_to_hit(task: Task, phrase: &str, semantic_context: bool) -> Hit {
    let subtitle = task
        .committee
        .try_loaded()
        .and_then(Option::as_ref)
        .map(|committee| committee.name.clone())
        .or_else(|| task.due_date.map(|date| date.to_string()));
    let panel = task.parent_id.unwrap_or(task.id);

    Hit {
        related: false,
        excerpt: passage(task.description.as_deref(), phrase, semantic_context),
        module: "tasks",
        rank: u8::from(!task.search_text.starts_with(phrase)),
        href: format!("/tasks?panel={panel}"),
        id: task.id,
        title: task.title,
        subtitle,
    }
}

async fn search_tasks(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
) -> laravel::Result<ModuleCandidates> {
    if !user.can(TaskPolicy::view_any, ()).await? {
        return Ok(ModuleCandidates::default());
    }

    let lexical_limit = if semantic.is_some() {
        CANDIDATE_POOL_LIMIT
    } else {
        PER_MODULE_LIMIT
    };

    let lexical_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        let rows = Task::query()
            .filter(Task::live() & Task::search_text.contains(phrase))
            .filter(Task::directly_visible_to(viewer))
            .with_where(Task::committee, Committee::live())
            .order_by((!Task::search_text.starts_with(phrase)).into_expr())
            .order_by(Task::updated_at.desc())
            .order_by(Task::id.desc())
            .limit(lexical_limit)
            .get()
            .await?;
        Ok::<Vec<Hit>, laravel::Error>(rows.into_iter().map(|task| task_to_hit(task, phrase, false)).collect())
    };

    let semantic_fut = async {
        let Some(q) = semantic else {
            return Ok(Vec::new());
        };
        let distance = db::col("task_embeddings.embedding").cosine_distance(&q.vector);
        let ranked: Vec<RankedIdRow> = db::table("tasks")
            .join(
                "task_embeddings",
                db::col("task_embeddings.task_id").eq(Task::id)
                    & db::col("task_embeddings.embedding_profile").eq(q.profile.as_str()),
            )
            .select((db::col("tasks.id").alias("id"), distance.clone().alias("distance")))
            .filter(Task::live())
            .filter(Task::directly_visible_to(viewer))
            .filter(distance.clone().le(q.max_distance))
            .order_by(distance)
            .order_by(Task::updated_at.desc())
            .order_by(Task::id.desc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        let mut by_id: HashMap<Uuid, Task> = Task::query()
            .filter(Task::id.is_in(&ids) & Task::live())
            .filter(Task::directly_visible_to(viewer))
            .with_where(Task::committee, Committee::live())
            .get()
            .await?
            .into_iter()
            .map(|task| (task.id, task))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id.remove(&row.id).map(|task| SemanticHit {
                        hit: task_to_hit(task, phrase, true),
                        distance: row.distance,
                    })
                })
                .collect(),
        )
    };

    let (lexical, semantic) = task::try_join!(lexical_fut, semantic_fut)?;
    Ok(ModuleCandidates { lexical, semantic })
}

fn note_to_hit(note: Note, phrase: &str, semantic_context: bool) -> Hit {
    Hit {
        related: false,
        excerpt: passage(note.content.as_deref(), phrase, semantic_context),
        module: "notes",
        rank: u8::from(!note.search_text.starts_with(phrase)),
        href: format!("/notes?panel={}", note.id),
        id: note.id,
        title: note.title,
        subtitle: Some(note.note_date.to_string()),
    }
}

async fn search_notes(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
) -> laravel::Result<ModuleCandidates> {
    if !user.can(NotePolicy::view_any, ()).await? {
        return Ok(ModuleCandidates::default());
    }

    let lexical_limit = if semantic.is_some() {
        CANDIDATE_POOL_LIMIT
    } else {
        PER_MODULE_LIMIT
    };

    let lexical_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        let rows = Note::query()
            .filter(
                Note::live()
                    & (Note::search_text.contains(phrase)
                        | Note::participants.exists_where(Person::live() & Person::search_text.contains(phrase))),
            )
            .filter(Note::visible_to(viewer))
            .order_by((!Note::search_text.starts_with(phrase)).into_expr())
            .order_by(Note::note_date.desc())
            .order_by(Note::id.desc())
            .limit(lexical_limit)
            .get()
            .await?;
        Ok::<Vec<Hit>, laravel::Error>(rows.into_iter().map(|note| note_to_hit(note, phrase, false)).collect())
    };

    let semantic_fut = async {
        let Some(q) = semantic else {
            return Ok(Vec::new());
        };
        // Existing notes remain searchable until the new paragraphs replace their chunks atomically.
        let notes_profile = crate::support::embeddings::note_profile(&q.profile);
        let profiles = [q.profile.as_str(), notes_profile.as_str()];
        let distance = db::col("note_chunks.embedding").cosine_distance(&q.vector);
        let min_distance = distance.clone().min();
        let ranked: Vec<RankedIdRow> = db::table("notes")
            .join(
                "note_chunks",
                db::col("note_chunks.note_id").eq(Note::id) & db::col("note_chunks.embedding_profile").is_in(profiles),
            )
            .select((db::col("notes.id").alias("id"), min_distance.clone().alias("distance")))
            .filter(Note::live())
            .filter(Note::visible_to(viewer))
            .filter(distance.le(q.max_distance))
            .group_by([Note::id])
            .order_by(min_distance)
            .order_by(Note::id.desc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        #[derive(db::FromRow)]
        struct Span {
            note_id: Uuid,
            char_start: i32,
            char_end: i32,
        }
        let spans: Vec<Span> = db::table("note_chunks")
            .select((db::col("note_id"), db::col("char_start"), db::col("char_end")))
            .filter(db::col("embedding_profile").is_in(profiles))
            .filter(db::col("note_id").is_in(&ids))
            .order_by(db::col("embedding").cosine_distance(&q.vector))
            .order_by(db::col("chunk_index"))
            .get()
            .await?;
        let mut nearest = HashMap::new();
        for span in spans {
            nearest.entry(span.note_id).or_insert(span);
        }
        let mut by_id: HashMap<Uuid, Note> = Note::query()
            .filter(Note::id.is_in(&ids) & Note::live())
            .filter(Note::visible_to(viewer))
            .get()
            .await?
            .into_iter()
            .map(|note| (note.id, note))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id.remove(&row.id).map(|mut note| {
                        if let (Some(span), Some(content)) = (nearest.get(&row.id), note.content.as_deref()) {
                            note.content = Some(
                                content
                                    .chars()
                                    .skip(span.char_start as usize)
                                    .take(span.char_end.saturating_sub(span.char_start) as usize)
                                    .collect(),
                            );
                        }
                        SemanticHit {
                            hit: note_to_hit(note, phrase, true),
                            distance: row.distance,
                        }
                    })
                })
                .collect(),
        )
    };

    let (lexical, semantic) = task::try_join!(lexical_fut, semantic_fut)?;
    Ok(ModuleCandidates { lexical, semantic })
}

fn person_to_hit(person: Person, phrase: &str) -> Hit {
    let subtitle = match (person.role_title.as_deref(), person.organization.as_deref()) {
        (Some(role), Some(org)) => Some(format!("{role} · {org}")),
        (Some(role), None) => Some(role.to_owned()),
        (None, Some(org)) => Some(org.to_owned()),
        (None, None) => None,
    };

    Hit {
        related: false,
        excerpt: None,
        module: "people",
        rank: u8::from(!person.search_text.starts_with(phrase)),
        href: format!("/people?panel={}", person.id),
        id: person.id,
        title: person.name().to_owned(),
        subtitle,
    }
}

async fn search_people(
    user: &User,
    phrase: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
) -> laravel::Result<ModuleCandidates> {
    if !user.can(PersonPolicy::view_any, ()).await? {
        return Ok(ModuleCandidates::default());
    }

    let lexical_limit = if semantic.is_some() {
        CANDIDATE_POOL_LIMIT
    } else {
        PER_MODULE_LIMIT
    };

    let lexical_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        let rows = Person::query()
            .filter(Person::live() & Person::search_text.contains(phrase))
            .order_by((!Person::search_text.starts_with(phrase)).into_expr())
            .order_by(Person::full_name.asc())
            .order_by(Person::id.asc())
            .limit(lexical_limit)
            .get()
            .await?;
        Ok::<Vec<Hit>, laravel::Error>(rows.into_iter().map(|person| person_to_hit(person, phrase)).collect())
    };

    let semantic_fut = async {
        let Some(q) = semantic else {
            return Ok(Vec::new());
        };
        let distance = db::col("person_embeddings.embedding").cosine_distance(&q.vector);
        let ranked: Vec<RankedIdRow> = db::table("people")
            .join(
                "person_embeddings",
                db::col("person_embeddings.person_id").eq(Person::id)
                    & db::col("person_embeddings.embedding_profile").eq(q.profile.as_str()),
            )
            .select((db::col("people.id").alias("id"), distance.clone().alias("distance")))
            .filter(Person::live())
            .filter(distance.clone().le(q.max_distance))
            .order_by(distance)
            .order_by(Person::full_name.asc())
            .order_by(Person::id.asc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        let mut by_id: HashMap<Uuid, Person> = Person::query()
            .filter(Person::id.is_in(&ids) & Person::live())
            .get()
            .await?
            .into_iter()
            .map(|person| (person.id, person))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id.remove(&row.id).map(|person| SemanticHit {
                        hit: person_to_hit(person, phrase),
                        distance: row.distance,
                    })
                })
                .collect(),
        )
    };

    let (lexical, semantic) = task::try_join!(lexical_fut, semantic_fut)?;
    Ok(ModuleCandidates { lexical, semantic })
}

fn committee_to_hit(committee: Committee, phrase: &str, semantic_context: bool) -> Hit {
    Hit {
        related: false,
        excerpt: passage(committee.description.as_deref(), phrase, semantic_context),
        module: "committees",
        rank: u8::from(!committee.search_text.starts_with(phrase)),
        href: format!("/committees?panel={}", committee.id),
        id: committee.id,
        title: committee.name,
        subtitle: committee.ownership,
    }
}

fn decision_to_hit(decision: CommitteeDecision, phrase: &str, semantic_context: bool) -> Hit {
    Hit {
        related: false,
        excerpt: passage(decision.rationale.as_deref(), phrase, semantic_context),
        module: "committees",
        rank: u8::from(!decision.search_text.starts_with(phrase)),
        href: format!("/committees?view=all&panel={}", decision.committee_id),
        id: decision.id,
        title: format!("{} · {}", decision.reference_code, decision.title),
        subtitle: Some(decision.committee.name.clone()),
    }
}

async fn search_committees(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
) -> laravel::Result<ModuleCandidates> {
    if !user.can(CommitteePolicy::view_any, ()).await? {
        return Ok(ModuleCandidates::default());
    }

    let lexical_limit = if semantic.is_some() {
        CANDIDATE_POOL_LIMIT
    } else {
        PER_MODULE_LIMIT
    };

    let lex_committees_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        Committee::query()
            .filter(Committee::live() & Committee::search_text.contains(phrase))
            .filter(Committee::visible_to(viewer))
            .order_by((!Committee::search_text.starts_with(phrase)).into_expr())
            .order_by(Committee::sort_order.asc())
            .order_by(Committee::id.asc())
            .limit(lexical_limit)
            .get()
            .await
    };

    let lex_decisions_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        CommitteeDecision::query()
            .filter(CommitteeDecision::live() & CommitteeDecision::search_text.contains(phrase))
            .with_required_where(
                CommitteeDecision::committee,
                db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
            )
            .order_by((!CommitteeDecision::search_text.starts_with(phrase)).into_expr())
            .order_by(CommitteeDecision::decision_date.desc())
            .order_by(CommitteeDecision::id.desc())
            .limit(lexical_limit)
            .get()
            .await
    };

    let sem_committees_fut = async {
        let Some(q) = semantic else {
            return Ok(Vec::new());
        };
        let distance = db::col("committee_embeddings.embedding").cosine_distance(&q.vector);
        let ranked: Vec<RankedIdRow> = db::table("committees")
            .join(
                "committee_embeddings",
                db::col("committee_embeddings.committee_id").eq(Committee::id)
                    & db::col("committee_embeddings.embedding_profile").eq(q.profile.as_str()),
            )
            .select((db::col("committees.id").alias("id"), distance.clone().alias("distance")))
            .filter(Committee::live())
            .filter(Committee::visible_to(viewer))
            .filter(distance.clone().le(q.max_distance))
            .order_by(distance)
            .order_by(Committee::sort_order.asc())
            .order_by(Committee::id.asc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        let mut by_id: HashMap<Uuid, Committee> = Committee::query()
            .filter(Committee::id.is_in(&ids) & Committee::live())
            .filter(Committee::visible_to(viewer))
            .get()
            .await?
            .into_iter()
            .map(|c| (c.id, c))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id.remove(&row.id).map(|c| SemanticHit {
                        hit: committee_to_hit(c, phrase, true),
                        distance: row.distance,
                    })
                })
                .collect(),
        )
    };

    let sem_decisions_fut = async {
        let Some(q) = semantic else {
            return Ok(Vec::new());
        };
        let distance = db::col("committee_decision_embeddings.embedding").cosine_distance(&q.vector);
        let ranked: Vec<RankedIdRow> = db::table("committee_decisions")
            .join(
                "committee_decision_embeddings",
                db::col("committee_decision_embeddings.committee_decision_id").eq(CommitteeDecision::id)
                    & db::col("committee_decision_embeddings.embedding_profile").eq(q.profile.as_str()),
            )
            .join(
                "committees",
                Committee::id.eq(CommitteeDecision::committee_id) & Committee::live(),
            )
            .select((
                db::col("committee_decisions.id").alias("id"),
                distance.clone().alias("distance"),
            ))
            .filter(CommitteeDecision::live())
            .filter(Committee::visible_to(viewer))
            .filter(distance.clone().le(q.max_distance))
            .order_by(distance)
            .order_by(CommitteeDecision::decision_date.desc())
            .order_by(CommitteeDecision::id.desc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        let mut by_id: HashMap<Uuid, CommitteeDecision> = CommitteeDecision::query()
            .filter(CommitteeDecision::id.is_in(&ids) & CommitteeDecision::live())
            .with_required_where(
                CommitteeDecision::committee,
                db::all([Some(Committee::live()), Committee::visible_to(viewer)]),
            )
            .get()
            .await?
            .into_iter()
            .map(|d| (d.id, d))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id.remove(&row.id).map(|d| SemanticHit {
                        hit: decision_to_hit(d, phrase, true),
                        distance: row.distance,
                    })
                })
                .collect(),
        )
    };

    let (lex_committees, lex_decisions, sem_committees, sem_decisions) = task::try_join!(
        lex_committees_fut,
        lex_decisions_fut,
        sem_committees_fut,
        sem_decisions_fut,
    )?;

    let mut lexical: Vec<Hit> = lex_committees
        .into_iter()
        .map(|c| committee_to_hit(c, phrase, false))
        .chain(lex_decisions.into_iter().map(|d| decision_to_hit(d, phrase, false)))
        .collect();
    lexical.sort_by_key(|hit| hit.rank);
    lexical.truncate(lexical_limit as usize);

    // Sort combined committee and decision semantic hits by true cosine distance ascending so a
    // strong decision match always outranks a weak committee match.
    let mut semantic = sem_committees;
    semantic.extend(sem_decisions);
    semantic.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    semantic.truncate(CANDIDATE_POOL_LIMIT as usize);

    Ok(ModuleCandidates { lexical, semantic })
}

fn kpi_to_hit(kpi: Kpi, phrase: &str, semantic_context: bool) -> Hit {
    Hit {
        related: false,
        excerpt: passage(kpi.notes.as_deref(), phrase, semantic_context),
        module: "kpis",
        rank: u8::from(!kpi.search_text.starts_with(phrase)),
        href: format!("/kpis?panel={}", kpi.id),
        id: kpi.id,
        title: kpi.name,
        subtitle: kpi.category,
    }
}

async fn search_kpis(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
) -> laravel::Result<ModuleCandidates> {
    if !user.can(KpiPolicy::view_any, ()).await? {
        return Ok(ModuleCandidates::default());
    }

    let lexical_limit = if semantic.is_some() {
        CANDIDATE_POOL_LIMIT
    } else {
        PER_MODULE_LIMIT
    };

    let lexical_fut = async {
        if !run_lexical {
            return Ok(Vec::new());
        }
        let rows = Kpi::query()
            .filter(Kpi::live() & Kpi::search_text.contains(phrase))
            .filter(Kpi::visible_to(viewer))
            .order_by((!Kpi::search_text.starts_with(phrase)).into_expr())
            .order_by(Kpi::sort_order.asc())
            .order_by(Kpi::id.asc())
            .limit(lexical_limit)
            .get()
            .await?;
        Ok::<Vec<Hit>, laravel::Error>(rows.into_iter().map(|kpi| kpi_to_hit(kpi, phrase, false)).collect())
    };

    let semantic_fut = async {
        let Some(q) = semantic else {
            return Ok(Vec::new());
        };
        let distance = db::col("kpi_embeddings.embedding").cosine_distance(&q.vector);
        let ranked: Vec<RankedIdRow> = db::table("kpis")
            .join(
                "kpi_embeddings",
                db::col("kpi_embeddings.kpi_id").eq(Kpi::id)
                    & db::col("kpi_embeddings.embedding_profile").eq(q.profile.as_str()),
            )
            .select((db::col("kpis.id").alias("id"), distance.clone().alias("distance")))
            .filter(Kpi::live())
            .filter(Kpi::visible_to(viewer))
            .filter(distance.clone().le(q.max_distance))
            .order_by(distance)
            .order_by(Kpi::sort_order.asc())
            .order_by(Kpi::id.asc())
            .limit(CANDIDATE_POOL_LIMIT)
            .get()
            .await?;

        if ranked.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<Uuid> = ranked.iter().map(|r| r.id).collect();
        let mut by_id: HashMap<Uuid, Kpi> = Kpi::query()
            .filter(Kpi::id.is_in(&ids) & Kpi::live())
            .filter(Kpi::visible_to(viewer))
            .get()
            .await?
            .into_iter()
            .map(|kpi| (kpi.id, kpi))
            .collect();

        Ok::<Vec<SemanticHit>, laravel::Error>(
            ranked
                .into_iter()
                .filter_map(|row| {
                    by_id.remove(&row.id).map(|kpi| SemanticHit {
                        hit: kpi_to_hit(kpi, phrase, true),
                        distance: row.distance,
                    })
                })
                .collect(),
        )
    };

    let (lexical, semantic) = task::try_join!(lexical_fut, semantic_fut)?;
    Ok(ModuleCandidates { lexical, semantic })
}
