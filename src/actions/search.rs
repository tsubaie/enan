pub(crate) mod aliases;
mod committees;
mod kpis;
mod lexical;
mod notes;
mod passages;
mod people;
mod ranking;
mod refine;
mod related;
mod semantic;
mod tasks;
mod visibility;

use committees::{committee_to_hit, decision_to_hit, search_committees};
use kpis::{kpi_to_hit, search_kpis};
use notes::{note_to_hit, search_notes};
use passages::passage;
use people::{person_to_hit, search_people};
use ranking::{apply_limits, select_semantic_hits};
use semantic::{embed_search_query, search_policy};
use tasks::{search_tasks, task_to_hit};

pub use ranking::{fuse_module_hits, merge_hits};
pub use related::{
    RelatedDecision, RelatedNote, RelatedTask, find_related_decisions, find_related_notes, find_related_tasks,
};
pub use semantic::{
    duplicate_min_similarity_for, min_similarity_for, note_passage_approval, semantic_search_available_for,
};
pub use visibility::RecentQuery;

use std::collections::{HashMap, HashSet};

use laravel::ai;
use laravel::db::{self, IntoExpr, Vector};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::task;
use serde::{Deserialize, Serialize};

use crate::actions::ai_settings;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    Tasks,
    Notes,
    People,
    Committees,
    Decisions,
    Kpis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
struct Identity {
    kind: SearchKind,
    id: Uuid,
}

impl Hit {
    fn identity(&self) -> Identity {
        Identity {
            kind: self.kind,
            id: self.id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub kind: SearchKind,
    #[serde(skip)]
    pub revision: i64,
    pub module: &'static str,
    pub id: Uuid,
    pub title: String,
    pub subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub highlights: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub related: bool,
    pub href: String,
    /// `0` when the normalized title/name starts with the query, `1` for a match anywhere else.
    pub rank: u8,
    #[serde(skip)]
    pub relevance: u8,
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

/// Internal semantic hit carrying its cosine distance for accurate cross-entity & cross-module ranking.
#[derive(Debug, Clone)]
struct SemanticHit {
    hit: Hit,
    distance: f64,
}

/// Per-module candidate pools returned before global relative-distance filtering and RRF fusion.
#[derive(Debug, Default)]
struct ModuleCandidates {
    kind: &'static str,
    lexical: Vec<Hit>,
    semantic: Vec<SemanticHit>,
}

#[derive(Debug, db::FromRow)]
struct RankedRecord {
    id: Uuid,
    revision: i64,
    distance: f64,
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
    let query = query.trim();
    let normalized = normalize(query);
    let cleaned = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    let phrase = cleaned.as_str();

    if phrase.chars().count() < MIN_QUERY_LENGTH || limit == 0 {
        return Ok(SearchResult::default());
    }

    let Some(current) = User::find(user.id).await?.filter(|current| current.is_active) else {
        return Ok(SearchResult::default());
    };
    let user = &current;
    let viewer = current.live_viewer_scope().await?;
    let identifier = phrase.chars().any(|c| c.is_ascii_digit()) && !phrase.contains(char::is_whitespace);
    let query_embedding =
        if !identifier && mode != SearchMode::Keyword && phrase.chars().count() >= MIN_SEMANTIC_QUERY_LENGTH {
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

    let alias_profile = if run_lexical && !identifier {
        aliases::for_viewer(user).await.unwrap_or_default()
    } else {
        None
    };
    let refinement = if alias_profile.is_none() && semantic.is_some() && mode == SearchMode::Hybrid {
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
    if mode != SearchMode::Keyword && !scope_is_current(user, viewer).await? {
        return Ok(SearchResult::default());
    }
    let (mut ready, unavailable) = collect_candidates(
        user,
        viewer,
        phrase,
        query,
        run_lexical,
        broad.as_ref().or(semantic),
        lexical::Pass::Direct,
    )
    .await;
    if run_lexical && lexical::typo_candidate(phrase) && ready.iter().all(|group| group.lexical.is_empty()) {
        let (fallback, _) = collect_candidates(user, viewer, phrase, query, true, None, lexical::Pass::Typo).await;
        for candidates in &mut ready {
            if let Some(group) = fallback.iter().find(|g| g.kind == candidates.kind) {
                candidates.lexical = group.lexical.clone();
            }
        }
    }
    if let Some(profile) = alias_profile.as_deref()
        && phrase.chars().count() >= MIN_SEMANTIC_QUERY_LENGTH
    {
        let (matches, _) =
            collect_candidates(user, viewer, phrase, query, true, None, lexical::Pass::Aliases(profile)).await;
        for group in matches {
            if let Some(pool) = ready.iter_mut().find(|pool| pool.kind == group.kind) {
                for mut hit in group.lexical {
                    if !pool.lexical.iter().any(|item| item.identity() == hit.identity()) {
                        hit.relevance = 2;
                        hit.rank = 1;
                        hit.related = true;
                        pool.lexical.push(hit);
                    }
                }
            }
        }
    }
    if let Some(plan) = refinement {
        let mut expanded = Vec::new();
        for term in &plan.terms {
            let (translated, _) = collect_candidates(user, viewer, term, term, true, None, lexical::Pass::Direct).await;
            expanded.extend(merge_hits(
                translated.into_iter().map(|group| group.lexical).collect(),
                9,
            ));
        }
        if let Ok(Some(mut related)) = plan.rank(user, phrase, &ready, expanded).await {
            let mut hits = merge_hits(ready.into_iter().map(|group| group.lexical).collect(), DEFAULT_LIMIT);
            hits.append(&mut related);
            let mut hits = visibility::retain_current(user, viewer, hits).await?;
            apply_limits(&mut hits, limit.min(DEFAULT_LIMIT));
            return Ok(SearchResult { hits, unavailable });
        }
    }

    if let Some(query) = semantic {
        select_semantic_hits(&mut ready, query.max_distance, alias_profile.is_some());
    }
    let mut lexical = Vec::new();
    let mut vectors = Vec::new();
    for group in ready {
        lexical.extend(group.lexical);
        vectors.extend(group.semantic);
    }
    lexical.sort_by_key(|hit| std::cmp::Reverse(hit.relevance));
    vectors.sort_by(|a, b| a.distance.total_cmp(&b.distance).then_with(|| a.hit.id.cmp(&b.hit.id)));
    let vector_hits = vectors.into_iter().map(|item| item.hit).collect();
    let fused = fuse_module_hits(lexical, vector_hits, usize::MAX);
    let mut hits = merge_hits(vec![fused], limit.min(DEFAULT_LIMIT));
    if alias_profile.is_some() && aliases::for_viewer(user).await? != alias_profile {
        hits.retain(|hit| !hit.related);
    }
    let hits = if semantic.is_some() || alias_profile.is_some() {
        visibility::retain_current(user, viewer, hits).await?
    } else {
        hits
    };
    Ok(SearchResult { hits, unavailable })
}

async fn scope_is_current(user: &User, viewer: Option<ViewerScope>) -> laravel::Result<bool> {
    let Some(current) = User::find(user.id).await? else {
        return Ok(false);
    };
    Ok(current.is_active && current.live_viewer_scope().await? == viewer)
}

/// The nearest rows as hits, without any record that was edited, hidden or deleted after it was ranked.
fn current_hits<T>(
    ranked: Vec<RankedRecord>,
    records: Vec<T>,
    key: impl Fn(&T) -> (Uuid, i64),
    to_hit: impl Fn(T) -> Hit,
) -> Vec<SemanticHit> {
    let mut current: HashMap<_, _> = records.into_iter().map(|record| (key(&record), record)).collect();
    ranked
        .into_iter()
        .filter_map(|row| {
            let record = current.remove(&(row.id, row.revision))?;
            Some(SemanticHit {
                hit: to_hit(record),
                distance: row.distance,
            })
        })
        .collect()
}

fn semantic_or_empty(result: laravel::Result<Vec<SemanticHit>>) -> Vec<SemanticHit> {
    result.unwrap_or_else(|_| {
        tracing::warn!("Semantic retrieval failed");
        Vec::new()
    })
}

async fn collect_candidates(
    user: &User,
    viewer: Option<ViewerScope>,
    phrase: &str,
    original: &str,
    run_lexical: bool,
    semantic: Option<&QueryEmbedding>,
    pass: lexical::Pass<'_>,
) -> (Vec<ModuleCandidates>, Vec<&'static str>) {
    let (tasks, notes, people, committees, kpis) = task::join!(
        search_tasks(user, viewer, phrase, original, run_lexical, semantic, pass),
        search_notes(user, viewer, phrase, original, run_lexical, semantic, pass),
        search_people(user, phrase, original, run_lexical, semantic, pass),
        search_committees(user, viewer, phrase, original, run_lexical, semantic, pass),
        search_kpis(user, viewer, phrase, original, run_lexical, semantic, pass),
    );

    let results: [(&'static str, laravel::Result<ModuleCandidates>); 5] = [
        ("tasks", tasks),
        ("notes", notes),
        ("people", people),
        ("committees", committees),
        ("kpis", kpis),
    ];

    let mut ready: Vec<ModuleCandidates> = Vec::with_capacity(results.len());
    let mut unavailable = Vec::new();

    for (module, result) in results {
        match result {
            Ok(mut candidates) => {
                candidates.kind = module;
                ready.push(candidates);
            }
            Err(_) => {
                tracing::warn!(module, "global search provider failed");
                unavailable.push(module);
            }
        }
    }

    (ready, unavailable)
}
