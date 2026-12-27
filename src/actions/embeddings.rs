use std::str::FromStr;

use laravel::ai;
use laravel::db::{self, Vector, values};
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::task;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::actions::{ai_settings, settings};
use crate::ai::budget::{self, BudgetReservation, ReservationRequest, Settlement};
use crate::ai::capabilities::{self, EMBEDDING_DIMENSIONS};
use crate::ai::providers::{self, ResolvedAttempt};
use crate::models::{AiRun, AiSlot, Committee, CommitteeDecision, Kpi, Note, Person, Task};
use crate::support::embeddings::{
    self, EmbeddingEntity, NoteChunkDraft, embedding_profile, estimate_worst_case_tokens, note_profile, sha256_hex,
};
use crate::support::pgvector;

/// Bounded number of records planned per embedding batch (`AI-B04`).
pub const EMBEDDING_BATCH_LIMIT: i64 = 24;
/// Maximum text inputs (chunks + single records) in one provider request so batches stay under
/// provider per-request limits and the 30-second timeout.
const MAX_BATCH_INPUTS: usize = 64;
/// Maximum total characters in one provider request.
const MAX_BATCH_CHARS: usize = 100_000;
/// Lease duration while a claimed dirty batch is queued/running to prevent double-billing bursts.
const DIRTY_CLAIM_SECONDS: i64 = 120;

/// Opaque queue item carried by `EmbedRecordBatch` (`AI-B10`: never carries titles, note text, or content).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DirtyTarget {
    pub entity_type: String,
    pub entity_id: Uuid,
    pub snapshot_at: Timestamp,
}

impl DirtyTarget {
    pub fn entity(&self) -> Option<EmbeddingEntity> {
        EmbeddingEntity::from_str(&self.entity_type).ok()
    }
}

/// Live policy-verified embedding target and canonical profile string.
#[derive(Debug, Clone)]
pub struct ActiveEmbeddingTarget {
    pub attempt: ResolvedAttempt,
    pub profile: String,
}

/// Result of planning one dirty or backfill batch (`AI-B04`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanOutcome {
    Skipped,
    NothingToDo,
    BudgetRefused(&'static str),
    Dispatched { run_id: Uuid, count: usize },
}

/// Result of executing a single pre-reserved `EmbedRecordBatch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchOutcome {
    Cancelled(&'static str),
    Failed(&'static str),
    Uncertain(&'static str),
    Completed {
        written: usize,
        discarded_stale: usize,
        deleted_missing: usize,
        cache_hits: usize,
    },
}

/// Summary returned by `reconcile_embeddings`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ReconcileReport {
    pub orphans_deleted: u64,
    pub queued_for_indexing: usize,
}

/// Summary returned by `backfill_all_sync` (`laravel embeddings:backfill`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BackfillReport {
    pub batches_run: usize,
    pub records_written: usize,
    pub records_discarded_stale: usize,
    pub stopped_reason: Option<&'static str>,
}

#[derive(Debug, Clone)]
enum RenderedPayload {
    Single {
        source_revision: i64,
        content_hash: String,
        text: String,
    },
    Note {
        content_hash: String,
        chunks: Vec<NoteChunkDraft>,
    },
}

impl RenderedPayload {
    fn content_hash(&self) -> &str {
        match self {
            Self::Single { content_hash, .. } | Self::Note { content_hash, .. } => content_hash,
        }
    }

    fn is_empty(&self) -> bool {
        match self {
            Self::Single { text, .. } => text.trim().is_empty(),
            Self::Note { chunks, .. } => chunks.is_empty(),
        }
    }

    fn input_texts(&self) -> Vec<&str> {
        match self {
            Self::Single { text, .. } => vec![text.as_str()],
            Self::Note { chunks, .. } => chunks.iter().map(|chunk| chunk.text.as_str()).collect(),
        }
    }

    fn input_count(&self) -> usize {
        match self {
            Self::Single { .. } => 1,
            Self::Note { chunks, .. } => chunks.len(),
        }
    }

    fn char_count(&self) -> usize {
        self.input_texts()
            .into_iter()
            .map(|text| text.chars().count())
            .fold(0_usize, usize::saturating_add)
    }

    fn worst_case_tokens(&self) -> u64 {
        self.input_texts()
            .into_iter()
            .map(estimate_worst_case_tokens)
            .fold(0_u64, u64::saturating_add)
    }
}

#[derive(Debug, db::FromRow)]
struct DirtyRow {
    entity_type: String,
    entity_id: Uuid,
    requested_at: Timestamp,
}

#[derive(Debug, db::FromRow)]
struct ExistingStateRow {
    embedding_profile: String,
    content_hash: String,
}

#[derive(Debug, db::FromRow)]
struct IdRow {
    id: Uuid,
}

#[derive(Debug, db::FromRow)]
struct ExistingHashRow {
    id: Uuid,
    content_hash: String,
}

/// Live readiness gate checked before planning, before calling a provider, and before writing vectors.
pub async fn active_indexing_target() -> laravel::Result<Option<ActiveEmbeddingTarget>> {
    let policy = providers::live_policy().await?;
    if !policy.enabled {
        return Ok(None);
    }

    let enabled = settings::get("ai.semantic_search_enabled")
        .await?
        .as_bool()
        .unwrap_or(false);
    let paused = settings::get("ai.semantic_indexing_paused")
        .await?
        .as_bool()
        .unwrap_or(false);
    if !enabled || paused {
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
    let expected_approval =
        ai_settings::semantic_approval_target(attempt.provider, &attempt.endpoint.canonical_url, &attempt.model);
    if approved.as_deref() != Some(expected_approval.as_str()) {
        return Ok(None);
    }

    let profile = embedding_profile(attempt.provider, &attempt.model);
    Ok(Some(ActiveEmbeddingTarget { attempt, profile }))
}

/// Count live eligible records that currently hold an embedding for `profile` across all six modules.
pub async fn count_indexed_records(profile: &str) -> laravel::Result<u64> {
    let notes_profile = note_profile(profile);
    let conn = db::default_connection()?;
    if !pgvector::embedding_tables_ready_on(&conn).await? {
        return Ok(0);
    }

    let (tasks, notes, people, committees, decisions, kpis) = task::try_join!(
        db::query!(
            "SELECT COUNT(*)::BIGINT
             FROM task_embeddings te
             INNER JOIN tasks t ON t.id = te.task_id AND t.deleted_at IS NULL
             WHERE te.embedding_profile = {profile}"
        )
        .scalar::<i64>(),
        db::query!(
            "SELECT COUNT(DISTINCT nc.note_id)::BIGINT
             FROM note_chunks nc
             INNER JOIN notes n ON n.id = nc.note_id AND n.deleted_at IS NULL
             WHERE nc.embedding_profile = {notes_profile}"
        )
        .scalar::<i64>(),
        db::query!(
            "SELECT COUNT(*)::BIGINT
             FROM person_embeddings pe
             INNER JOIN people p ON p.id = pe.person_id AND p.deleted_at IS NULL
             WHERE pe.embedding_profile = {profile}"
        )
        .scalar::<i64>(),
        db::query!(
            "SELECT COUNT(*)::BIGINT
             FROM committee_embeddings ce
             INNER JOIN committees c ON c.id = ce.committee_id AND c.deleted_at IS NULL
             WHERE ce.embedding_profile = {profile}"
        )
        .scalar::<i64>(),
        db::query!(
            "SELECT COUNT(*)::BIGINT
             FROM committee_decision_embeddings de
             INNER JOIN committee_decisions d ON d.id = de.committee_decision_id AND d.deleted_at IS NULL
             INNER JOIN committees c ON c.id = d.committee_id AND c.deleted_at IS NULL
             WHERE de.embedding_profile = {profile}"
        )
        .scalar::<i64>(),
        db::query!(
            "SELECT COUNT(*)::BIGINT
             FROM kpi_embeddings ke
             INNER JOIN kpis k ON k.id = ke.kpi_id AND k.deleted_at IS NULL
             WHERE ke.embedding_profile = {profile}"
        )
        .scalar::<i64>(),
    )?;

    let sum = [tasks, notes, people, committees, decisions, kpis]
        .into_iter()
        .map(|value| u64::try_from(value.unwrap_or(0).max(0)).unwrap_or(0))
        .sum();

    Ok(sum)
}

/// Whether an embedding indexing or backfill batch is currently reserved/in flight or queued dirty.
pub async fn has_in_flight_work() -> laravel::Result<bool> {
    let reserved = AiRun::STATUS_RESERVED;
    let in_flight: bool = db::query!(
        "SELECT EXISTS(
            SELECT 1 FROM ai_runs
            WHERE status = {reserved}
              AND capability IN ('embedding_index', 'embedding_backfill')
        )"
    )
    .scalar()
    .await?
    .unwrap_or(false);

    if in_flight {
        return Ok(true);
    }

    has_dirty_records().await
}

/// Record one opaque dirty entity ID and enqueue the free batch planner when semantic search is active.
pub async fn mark_dirty(entity: EmbeddingEntity, id: Uuid) -> laravel::Result<()> {
    mark_dirty_many(entity, &[id]).await
}

/// Record opaque dirty entity IDs (`AI-B10`: zero content) and enqueue the free batch planner.
/// Boxed so callers (`tasks::create`, `notes::add`, `proposals::commit`) keep shallow async frames.
pub async fn mark_dirty_many(entity: EmbeddingEntity, ids: &[Uuid]) -> laravel::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }

    Box::pin(async move {
        // Fast path when semantic search or AI is off: zero dirty writes and zero background jobs.
        let ai_on = settings::get("ai.enabled").await?.as_bool().unwrap_or(false);
        let semantic_on = settings::get("ai.semantic_search_enabled")
            .await?
            .as_bool()
            .unwrap_or(false);
        if !ai_on || !semantic_on {
            return Ok(());
        }

        upsert_dirty_rows(entity, ids).await?;

        let paused = settings::get("ai.semantic_indexing_paused")
            .await?
            .as_bool()
            .unwrap_or(false);
        if !paused {
            let _ = crate::jobs::PlanEmbeddingBatch.dispatch().await?;
        }

        Ok(())
    })
    .await
}

async fn upsert_dirty_rows(entity: EmbeddingEntity, ids: &[Uuid]) -> laravel::Result<()> {
    let now = laravel::now();
    let entity_type = entity.as_str();
    let rows: Vec<_> = ids
        .iter()
        .map(|&id| {
            values! {
                entity_type: entity_type,
                entity_id: id,
                requested_at: now.clone(),
                claimed_until: None::<Timestamp>,
            }
        })
        .collect();

    db::table("embedding_dirty_records")
        .upsert(rows, ["entity_type", "entity_id"], ["requested_at", "claimed_until"])
        .await?;

    Ok(())
}

/// Immediately remove stored embeddings and dirty markers when records are soft-deleted.
/// Local PostgreSQL delete only — makes zero outbound AI calls.
pub async fn delete_for(entity: EmbeddingEntity, ids: &[Uuid]) -> laravel::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }

    Box::pin(async move {
        let entity_type = entity.as_str();
        db::table("search_aliases")
            .filter(db::col("entity_type").eq(entity_type) & db::col("entity_id").is_in(ids))
            .delete()
            .await?;
        db::table("embedding_dirty_records")
            .filter(db::col("entity_type").eq(entity_type) & db::col("entity_id").is_in(ids))
            .delete()
            .await?;

        let conn = db::default_connection()?;
        if pgvector::embedding_tables_ready_on(&conn).await? {
            db::table(entity.table_name())
                .filter(db::col(entity.id_column()).is_in(ids))
                .delete()
                .await?;
        }

        Ok(())
    })
    .await
}

/// Clear all stored vectors across the six companion tables and pending dirty markers (`AI-B15`).
pub async fn clear_all() -> laravel::Result<()> {
    db::table("search_aliases").delete().await?;
    db::table("embedding_dirty_records").delete().await?;

    let conn = db::default_connection()?;
    if pgvector::embedding_tables_ready_on(&conn).await? {
        for entity in EmbeddingEntity::ALL {
            db::table(entity.table_name()).delete().await?;
        }
    }

    Ok(())
}

/// Atomically claim up to `EMBEDDING_BATCH_LIMIT` unclaimed dirty records using `FOR UPDATE SKIP LOCKED`
/// so concurrent edits or overlapping triggers never double-bill the same records.
async fn claim_dirty_rows() -> laravel::Result<Vec<DirtyRow>> {
    let now: Timestamp = laravel::now().into();
    let lease_until: Timestamp = laravel::now().plus(DIRTY_CLAIM_SECONDS.seconds()).into();

    db::transaction(async |_| {
        let rows = db::query!(
            "SELECT entity_type, entity_id, requested_at
             FROM embedding_dirty_records
             WHERE claimed_until IS NULL OR claimed_until <= {now}
             ORDER BY requested_at ASC
             LIMIT {EMBEDDING_BATCH_LIMIT}
             FOR UPDATE SKIP LOCKED"
        )
        .select_as::<DirtyRow>()
        .await?;

        for row in &rows {
            let entity_type = row.entity_type.as_str();
            let entity_id = row.entity_id;
            db::query!(
                "UPDATE embedding_dirty_records
                 SET claimed_until = {lease_until}
                 WHERE entity_type = {entity_type} AND entity_id = {entity_id}"
            )
            .update()
            .await?;
        }

        Ok(rows)
    })
    .await
}

async fn release_dirty_leases(items: &[(String, Uuid)]) -> laravel::Result<()> {
    for (entity_type, entity_id) in items {
        let entity_type = entity_type.as_str();
        let entity_id = *entity_id;
        db::query!(
            "UPDATE embedding_dirty_records
             SET claimed_until = NULL
             WHERE entity_type = {entity_type} AND entity_id = {entity_id}"
        )
        .update()
        .await?;
    }
    Ok(())
}

/// Free batch planner for incremental writes: claims opaque dirty IDs with a lease, enforces chunk
/// and character caps, reserves budget BEFORE dispatching `EmbedRecordBatch` (`AI-B04`).
pub async fn plan_dirty_batch() -> laravel::Result<PlanOutcome> {
    let Some(target) = active_indexing_target().await? else {
        return Ok(PlanOutcome::Skipped);
    };

    let rows = claim_dirty_rows().await?;
    if rows.is_empty() {
        return Ok(PlanOutcome::NothingToDo);
    }

    let mut targets = Vec::new();
    let mut deferred = Vec::new();
    let mut total_inputs = 0_usize;
    let mut total_chars = 0_usize;
    let mut total_tokens = 0_u64;

    for row in rows {
        let Some(entity) = EmbeddingEntity::from_str(&row.entity_type).ok() else {
            remove_dirty_marker(&row.entity_type, row.entity_id, row.requested_at).await?;
            continue;
        };

        let Some(rendered) = load_and_render(entity, row.entity_id).await? else {
            delete_for(entity, &[row.entity_id]).await?;
            continue;
        };

        if rendered.is_empty() {
            delete_for(entity, &[row.entity_id]).await?;
            continue;
        }

        if is_up_to_date(entity, row.entity_id, &target.profile, rendered.content_hash()).await? {
            remove_dirty_marker(entity.as_str(), row.entity_id, row.requested_at).await?;
            continue;
        }

        let next_inputs = rendered.input_count();
        let next_chars = rendered.char_count();
        if !targets.is_empty()
            && (total_inputs + next_inputs > MAX_BATCH_INPUTS || total_chars + next_chars > MAX_BATCH_CHARS)
        {
            deferred.push((row.entity_type, row.entity_id));
            continue;
        }

        total_inputs += next_inputs;
        total_chars += next_chars;
        total_tokens = total_tokens.saturating_add(rendered.worst_case_tokens());
        targets.push(DirtyTarget {
            entity_type: entity.as_str().to_owned(),
            entity_id: row.entity_id,
            snapshot_at: row.requested_at,
        });
    }

    if !deferred.is_empty() {
        release_dirty_leases(&deferred).await?;
    }

    if targets.is_empty() {
        return Ok(PlanOutcome::NothingToDo);
    }

    let claimed_pairs: Vec<(String, Uuid)> = targets
        .iter()
        .map(|item| (item.entity_type.clone(), item.entity_id))
        .collect();

    let outcome = reserve_and_dispatch(&target, "embedding_index", targets, total_tokens).await?;
    if matches!(outcome, PlanOutcome::BudgetRefused(_)) {
        release_dirty_leases(&claimed_pairs).await?;
    }

    Ok(outcome)
}

/// Shared bounded batch preparation for both queued `BackfillEmbeddings` and `laravel embeddings:backfill`.
async fn prepare_backfill_batch(target: &ActiveEmbeddingTarget) -> laravel::Result<(Vec<DirtyTarget>, u64)> {
    let candidates = collect_unindexed_candidates(&target.profile, EMBEDDING_BATCH_LIMIT as usize).await?;
    if candidates.is_empty() {
        return Ok((Vec::new(), 0));
    }

    let now: Timestamp = laravel::now().into();
    let mut targets = Vec::new();
    let mut total_inputs = 0_usize;
    let mut total_chars = 0_usize;
    let mut total_tokens = 0_u64;

    for (entity, id) in candidates {
        let Some(rendered) = load_and_render(entity, id).await? else {
            delete_for(entity, &[id]).await?;
            continue;
        };
        if rendered.is_empty() {
            delete_for(entity, &[id]).await?;
            continue;
        }
        if is_up_to_date(entity, id, &target.profile, rendered.content_hash()).await? {
            continue;
        }

        let next_inputs = rendered.input_count();
        let next_chars = rendered.char_count();
        if !targets.is_empty()
            && (total_inputs + next_inputs > MAX_BATCH_INPUTS || total_chars + next_chars > MAX_BATCH_CHARS)
        {
            break;
        }

        total_inputs += next_inputs;
        total_chars += next_chars;
        total_tokens = total_tokens.saturating_add(rendered.worst_case_tokens());
        targets.push(DirtyTarget {
            entity_type: entity.as_str().to_owned(),
            entity_id: id,
            snapshot_at: now,
        });
    }

    Ok((targets, total_tokens))
}

async fn has_reserved_backfill_run() -> laravel::Result<bool> {
    let reserved = AiRun::STATUS_RESERVED;
    let exists: bool = db::query!(
        "SELECT EXISTS(
            SELECT 1 FROM ai_runs
            WHERE status = {reserved} AND capability = 'embedding_backfill'
        )"
    )
    .scalar()
    .await?
    .unwrap_or(false);

    Ok(exists)
}

/// Free batch planner for bulk backfill: skips if another backfill batch is already reserved/in flight,
/// enforces chunk/char limits and both monthly + backfill budget caps BEFORE dispatching.
pub async fn plan_backfill_batch() -> laravel::Result<PlanOutcome> {
    let conn = db::default_connection()?;
    let _ = pgvector::ensure_enabled_if_available(&conn).await?;
    let _ = pgvector::ensure_embedding_tables_on(&conn).await?;

    let Some(target) = active_indexing_target().await? else {
        return Ok(PlanOutcome::Skipped);
    };

    if has_reserved_backfill_run().await? {
        return Ok(PlanOutcome::Skipped);
    }

    let (targets, total_tokens) = prepare_backfill_batch(&target).await?;
    if targets.is_empty() {
        return Ok(PlanOutcome::NothingToDo);
    }

    reserve_and_dispatch(&target, "embedding_backfill", targets, total_tokens).await
}

async fn reserve_batch(
    target: &ActiveEmbeddingTarget,
    capability: &'static str,
    item_count: usize,
    total_worst_case_tokens: u64,
) -> laravel::Result<Result<BudgetReservation, &'static str>> {
    let max_cost_micros = capabilities::embedding_cost_micros(target.attempt.pricing, total_worst_case_tokens);

    match budget::reserve(ReservationRequest {
        actor_id: None,
        capability: capability.to_owned(),
        source_type: Some("embedding_batch".to_owned()),
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: target.attempt.provider.as_str().to_owned(),
        model: target.attempt.model.clone(),
        destination_kind: target.attempt.endpoint.destination_kind().to_owned(),
        destination_label: target.attempt.endpoint.destination_label.clone(),
        max_cost_micros,
    })
    .await?
    {
        Ok(reservation) => Ok(Ok(reservation)),
        Err(refusal) => {
            tracing::warn!(
                capability,
                reason = refusal.code(),
                item_count,
                "Embedding batch refused by budget admission"
            );
            Ok(Err(refusal.code()))
        }
    }
}

async fn reserve_and_dispatch(
    target: &ActiveEmbeddingTarget,
    capability: &'static str,
    items: Vec<DirtyTarget>,
    total_worst_case_tokens: u64,
) -> laravel::Result<PlanOutcome> {
    let count = items.len();
    let reservation = match reserve_batch(target, capability, count, total_worst_case_tokens).await? {
        Ok(reservation) => reservation,
        Err(code) => return Ok(PlanOutcome::BudgetRefused(code)),
    };

    let job = crate::jobs::EmbedRecordBatch {
        run_id: reservation.run_id,
        capability: capability.to_owned(),
        expected_profile: target.profile.clone(),
        items,
    };

    if let Err(error) = job.dispatch().await {
        let _ = budget::settle(reservation.run_id, Settlement::Cancelled { attempts: 0 }).await;
        return Err(error);
    }

    Ok(PlanOutcome::Dispatched {
        run_id: reservation.run_id,
        count,
    })
}

/// Execute one pre-reserved paid embedding batch with pre-flight policy checks, dimension validation,
/// cache-aware settlement, post-flight policy recheck, stale-write CAS, and atomic `note_chunks` writes.
pub async fn execute_batch(
    run_id: Uuid,
    capability: &str,
    expected_profile: &str,
    items: &[DirtyTarget],
) -> laravel::Result<BatchOutcome> {
    let item_pairs: Vec<(String, Uuid)> = items
        .iter()
        .map(|item| (item.entity_type.clone(), item.entity_id))
        .collect();

    let Some(target) = active_indexing_target().await? else {
        budget::settle(run_id, Settlement::Cancelled { attempts: 0 }).await?;
        release_dirty_leases(&item_pairs).await?;
        return Ok(BatchOutcome::Cancelled("policy_disabled"));
    };

    if target.profile != expected_profile {
        budget::settle(run_id, Settlement::Cancelled { attempts: 0 }).await?;
        release_dirty_leases(&item_pairs).await?;
        return Ok(BatchOutcome::Cancelled("profile_changed"));
    }

    let mut prepared: Vec<(EmbeddingEntity, DirtyTarget, RenderedPayload)> = Vec::new();
    let mut flat_inputs: Vec<String> = Vec::new();
    let mut deleted_missing = 0usize;

    for item in items {
        let Some(entity) = item.entity() else {
            continue;
        };
        let Some(rendered) = load_and_render(entity, item.entity_id).await? else {
            delete_for(entity, &[item.entity_id]).await?;
            deleted_missing += 1;
            continue;
        };
        if rendered.is_empty() {
            delete_for(entity, &[item.entity_id]).await?;
            deleted_missing += 1;
            continue;
        }
        if is_up_to_date(entity, item.entity_id, &target.profile, rendered.content_hash()).await? {
            remove_dirty_marker(entity.as_str(), item.entity_id, item.snapshot_at).await?;
            continue;
        }
        for text in rendered.input_texts() {
            flat_inputs.push(text.to_owned());
        }
        prepared.push((entity, item.clone(), rendered));
    }

    if flat_inputs.is_empty() {
        budget::settle(run_id, Settlement::Cancelled { attempts: 0 }).await?;
        return Ok(BatchOutcome::Cancelled("nothing_to_embed"));
    }

    let mut request = ai::embeddings(flat_inputs.clone())
        .provider(target.attempt.target.clone())
        .model(target.attempt.model.as_str())
        .for_document()
        .cache()
        .timeout(30.seconds());
    if capabilities::supports_dimension_truncation(target.attempt.provider) {
        request = request.dimensions(EMBEDDING_DIMENSIONS);
    }

    let response = match request.await {
        Ok(response) => response,
        Err(error) => {
            let reason = providers::classify_provider_error(&error);
            if reason == "timeout" {
                let reserved = run_reserved_micros(run_id).await?;
                budget::settle(
                    run_id,
                    Settlement::Uncertain {
                        held_micros: reserved,
                        attempts: 1,
                        error_code: reason,
                    },
                )
                .await?;
                release_dirty_leases(&item_pairs).await?;
                tracing::warn!(%run_id, capability, reason, "Embedding batch timed out; hold retained");
                return Ok(BatchOutcome::Uncertain(reason));
            }

            budget::settle(
                run_id,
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
            release_dirty_leases(&item_pairs).await?;
            tracing::warn!(%run_id, capability, reason, "Embedding batch failed");
            return Ok(BatchOutcome::Failed(reason));
        }
    };

    let input_tokens = response.usage.input_tokens;
    let actual_micros = if response.cache_misses == 0 {
        0
    } else {
        capabilities::embedding_cost_micros(target.attempt.pricing, input_tokens).unwrap_or(0)
    };

    let expected_dims = EMBEDDING_DIMENSIONS as usize;
    let dims_ok = response.embeddings.len() == flat_inputs.len()
        && response
            .embeddings
            .iter()
            .all(|vec| vec.as_slice().len() == expected_dims);

    if !dims_ok {
        budget::settle(
            run_id,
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
        release_dirty_leases(&item_pairs).await?;
        tracing::warn!(%run_id, capability, "Embedding batch returned unexpected vector count or dimensions");
        return Ok(BatchOutcome::Failed("dimension_mismatch"));
    }

    budget::settle(
        run_id,
        Settlement::Completed {
            actual_micros,
            input_tokens,
            output_tokens: 0,
            audio_seconds: 0,
            attempts: 1,
        },
    )
    .await?;

    // Post-flight recheck: if semantic search was disabled/paused or the model/profile changed
    // while the provider call was in flight, discard all returned vectors cleanly.
    let Some(live_after) = active_indexing_target().await? else {
        release_dirty_leases(&item_pairs).await?;
        return Ok(BatchOutcome::Completed {
            written: 0,
            discarded_stale: prepared.len(),
            deleted_missing,
            cache_hits: response.cache_hits,
        });
    };
    if live_after.profile != expected_profile {
        release_dirty_leases(&item_pairs).await?;
        return Ok(BatchOutcome::Completed {
            written: 0,
            discarded_stale: prepared.len(),
            deleted_missing,
            cache_hits: response.cache_hits,
        });
    }

    let mut vectors = response.embeddings.into_iter();
    let mut written = 0usize;
    let mut discarded_stale = 0usize;

    for (entity, item, captured) in prepared {
        let count = captured.input_texts().len();
        let entity_vectors: Vec<Vector> = vectors
            .by_ref()
            .take(count)
            .map(|emb| Vector::from(emb.into_vec()))
            .collect();

        if entity_vectors.len() != count {
            discarded_stale += 1;
            continue;
        }

        match persist_if_fresh(entity, &item, expected_profile, &captured, entity_vectors).await? {
            PersistStatus::Written => written += 1,
            PersistStatus::DiscardedStale => discarded_stale += 1,
            PersistStatus::DeletedMissing => deleted_missing += 1,
        }
    }

    Ok(BatchOutcome::Completed {
        written,
        discarded_stale,
        deleted_missing,
        cache_hits: response.cache_hits,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersistStatus {
    Written,
    DiscardedStale,
    DeletedMissing,
}

/// Write a single-vector entity embedding only if its live rendered hash still matches `expected_hash`.
pub async fn persist_single_if_fresh(
    entity: EmbeddingEntity,
    item: &DirtyTarget,
    profile: &str,
    expected_hash: &str,
    source_revision: i64,
    vector: Vector,
) -> laravel::Result<PersistStatus> {
    let captured = RenderedPayload::Single {
        source_revision,
        content_hash: expected_hash.to_owned(),
        text: String::new(),
    };
    persist_if_fresh(entity, item, profile, &captured, vec![vector]).await
}

/// Stale-write CAS: re-reads the live entity inside a transaction right before writing.
/// Never overwrites a newer edit with an older out-of-order job, never persists embeddings for a
/// record deleted mid-flight, and replaces all `note_chunks` atomically.
async fn persist_if_fresh(
    entity: EmbeddingEntity,
    item: &DirtyTarget,
    profile: &str,
    captured: &RenderedPayload,
    vectors: Vec<Vector>,
) -> laravel::Result<PersistStatus> {
    let now = laravel::now();

    db::transaction(async |_| {
        let Some(live) = load_and_render(entity, item.entity_id).await? else {
            db::table(entity.table_name())
                .filter(db::col(entity.id_column()).eq(item.entity_id))
                .delete()
                .await?;
            remove_dirty_marker(entity.as_str(), item.entity_id, item.snapshot_at).await?;
            return Ok(PersistStatus::DeletedMissing);
        };

        if live.content_hash() != captured.content_hash() {
            // A newer edit landed while the provider call was in flight: clear the lease so the
            // newer version gets picked up promptly and discard this older vector.
            release_dirty_leases(&[(item.entity_type.clone(), item.entity_id)]).await?;
            return Ok(PersistStatus::DiscardedStale);
        }

        match captured {
            RenderedPayload::Single {
                source_revision,
                content_hash,
                ..
            } => {
                let vector = vectors.into_iter().next().expect("single vector present");
                let row = db::Values::new()
                    .set(entity.id_column(), item.entity_id)
                    .set("embedding", vector)
                    .set("embedding_profile", profile)
                    .set("content_hash", content_hash.as_str())
                    .set("source_revision", *source_revision)
                    .set("embedded_at", now.clone());
                db::table(entity.table_name())
                    .upsert(
                        row,
                        [entity.id_column()],
                        [
                            "embedding",
                            "embedding_profile",
                            "content_hash",
                            "source_revision",
                            "embedded_at",
                        ],
                    )
                    .await?;
            }
            RenderedPayload::Note { content_hash, chunks } => {
                db::table("note_chunks")
                    .filter(db::col("note_id").eq(item.entity_id))
                    .delete()
                    .await?;

                let notes_profile = note_profile(profile);
                let rows: Vec<_> = chunks
                    .iter()
                    .zip(vectors)
                    .map(|(chunk, vector)| {
                        values! {
                            id: laravel::str::uuid7(),
                            note_id: item.entity_id,
                            chunk_index: chunk.chunk_index,
                            char_start: chunk.char_start,
                            char_end: chunk.char_end,
                            content_hash: content_hash.as_str(),
                            embedding_profile: notes_profile.as_str(),
                            embedding: vector,
                            embedded_at: now.clone(),
                        }
                    })
                    .collect();

                if !rows.is_empty() {
                    db::table("note_chunks").insert(rows).await?;
                }
            }
        }

        remove_dirty_marker(entity.as_str(), item.entity_id, item.snapshot_at).await?;

        Ok(PersistStatus::Written)
    })
    .await
}

/// Whether `embedding_dirty_records` still has unclaimed items ready to drain.
pub async fn has_dirty_records() -> laravel::Result<bool> {
    let now: Timestamp = laravel::now().into();
    let exists: bool = db::query!(
        "SELECT EXISTS(
            SELECT 1 FROM embedding_dirty_records
            WHERE claimed_until IS NULL OR claimed_until <= {now}
        )"
    )
    .scalar()
    .await?
    .unwrap_or(false);
    Ok(exists)
}

/// Whether any live record still lacks an embedding for `profile`.
pub async fn has_unindexed_records(profile: &str) -> laravel::Result<bool> {
    let next = collect_unindexed_candidates(profile, 1).await?;
    Ok(!next.is_empty())
}

/// Periodic reconciliation sweep:
/// 1. Purges embeddings for soft-deleted records and decisions under soft-deleted committees.
/// 2. Detects live records missing embeddings OR whose linked committee/participant changed after
///    `embedded_at`, and queues them for indexing.
pub async fn reconcile_embeddings() -> laravel::Result<ReconcileReport> {
    let conn = db::default_connection()?;
    if !pgvector::embedding_tables_ready_on(&conn).await? {
        return Ok(ReconcileReport::default());
    }

    let mut report = ReconcileReport {
        orphans_deleted: purge_trashed_embeddings().await?,
        queued_for_indexing: 0,
    };

    let Some(target) = active_indexing_target().await? else {
        return Ok(report);
    };

    let mut stale: Vec<(EmbeddingEntity, Uuid)> =
        collect_unindexed_candidates(&target.profile, EMBEDDING_BATCH_LIMIT as usize).await?;

    if stale.len() < EMBEDDING_BATCH_LIMIT as usize {
        let budget_left = (EMBEDDING_BATCH_LIMIT as usize) - stale.len();
        let linked_stale = find_stale_linked_records(&target.profile, budget_left).await?;
        for pair in linked_stale {
            if !stale.contains(&pair) {
                stale.push(pair);
            }
        }
    }

    if !stale.is_empty() {
        for entity in EmbeddingEntity::ALL {
            let ids: Vec<Uuid> = stale
                .iter()
                .filter_map(|(kind, id)| (*kind == entity).then_some(*id))
                .collect();
            if !ids.is_empty() {
                upsert_dirty_rows(entity, &ids).await?;
                report.queued_for_indexing += ids.len();
            }
        }
        let _ = crate::jobs::PlanEmbeddingBatch.dispatch().await?;
    }

    Ok(report)
}

/// Run backfill batches synchronously until all eligible records are indexed or stopped by policy/budget.
/// Used by `laravel embeddings:backfill`.
pub async fn backfill_all_sync() -> laravel::Result<BackfillReport> {
    let conn = db::default_connection()?;
    let _ = pgvector::ensure_enabled_if_available(&conn).await?;
    let _ = pgvector::ensure_embedding_tables_on(&conn).await?;

    let Some(target) = active_indexing_target().await? else {
        return Ok(BackfillReport {
            stopped_reason: Some("semantic_search_inactive"),
            ..Default::default()
        });
    };

    let mut report = BackfillReport::default();

    loop {
        let (items, total_tokens) = prepare_backfill_batch(&target).await?;
        if items.is_empty() {
            break;
        }

        let reservation = match reserve_batch(&target, "embedding_backfill", items.len(), total_tokens).await? {
            Ok(reservation) => reservation,
            Err(code) => {
                report.stopped_reason = Some(code);
                break;
            }
        };

        report.batches_run += 1;
        match execute_batch(reservation.run_id, "embedding_backfill", &target.profile, &items).await? {
            BatchOutcome::Completed {
                written,
                discarded_stale,
                ..
            } => {
                report.records_written += written;
                report.records_discarded_stale += discarded_stale;
                if written == 0 && discarded_stale == 0 {
                    break;
                }
            }
            BatchOutcome::Cancelled(reason) | BatchOutcome::Failed(reason) | BatchOutcome::Uncertain(reason) => {
                report.stopped_reason = Some(reason);
                break;
            }
        }
    }

    Ok(report)
}

async fn purge_trashed_embeddings() -> laravel::Result<u64> {
    let mut deleted = 0_u64;

    deleted += db::query!(
        "DELETE FROM task_embeddings te
         USING tasks t
         WHERE te.task_id = t.id AND t.deleted_at IS NOT NULL"
    )
    .delete()
    .await?;

    deleted += db::query!(
        "DELETE FROM note_chunks nc
         USING notes n
         WHERE nc.note_id = n.id AND n.deleted_at IS NOT NULL"
    )
    .delete()
    .await?;

    deleted += db::query!(
        "DELETE FROM person_embeddings pe
         USING people p
         WHERE pe.person_id = p.id AND p.deleted_at IS NOT NULL"
    )
    .delete()
    .await?;

    deleted += db::query!(
        "DELETE FROM committee_embeddings ce
         USING committees c
         WHERE ce.committee_id = c.id AND c.deleted_at IS NOT NULL"
    )
    .delete()
    .await?;

    deleted += db::query!(
        "DELETE FROM committee_decision_embeddings de
         USING committee_decisions d
         LEFT JOIN committees c ON c.id = d.committee_id
         WHERE de.committee_decision_id = d.id
           AND (d.deleted_at IS NOT NULL OR c.id IS NULL OR c.deleted_at IS NOT NULL)"
    )
    .delete()
    .await?;

    deleted += db::query!(
        "DELETE FROM kpi_embeddings ke
         USING kpis k
         WHERE ke.kpi_id = k.id AND k.deleted_at IS NOT NULL"
    )
    .delete()
    .await?;

    Ok(deleted)
}

/// Find live records missing an embedding for `profile` across all six modules.
/// Checks presence (`IS NULL` / `NOT EXISTS`) rather than `source_revision` so non-indexed edits
/// (task status, priority, due date) can never starve backfill.
async fn collect_unindexed_candidates(profile: &str, limit: usize) -> laravel::Result<Vec<(EmbeddingEntity, Uuid)>> {
    let notes_profile = note_profile(profile);
    let mut out = Vec::with_capacity(limit);

    for entity in EmbeddingEntity::ALL {
        if out.len() >= limit {
            break;
        }
        let remaining = i64::try_from(limit - out.len()).unwrap_or(0);
        let rows: Vec<IdRow> = match entity {
            EmbeddingEntity::Task => {
                db::query!(
                    "SELECT t.id
                     FROM tasks t
                     LEFT JOIN task_embeddings te
                       ON te.task_id = t.id AND te.embedding_profile = {profile}
                     WHERE t.deleted_at IS NULL AND te.task_id IS NULL
                     ORDER BY t.updated_at DESC
                     LIMIT {remaining}"
                )
                .select_as::<IdRow>()
                .await?
            }
            EmbeddingEntity::Note => {
                db::query!(
                    "SELECT n.id
                     FROM notes n
                     WHERE n.deleted_at IS NULL
                       AND NOT EXISTS (
                           SELECT 1 FROM note_chunks nc
                           WHERE nc.note_id = n.id AND nc.embedding_profile = {notes_profile}
                       )
                     ORDER BY n.updated_at DESC
                     LIMIT {remaining}"
                )
                .select_as::<IdRow>()
                .await?
            }
            EmbeddingEntity::Person => {
                db::query!(
                    "SELECT p.id
                     FROM people p
                     LEFT JOIN person_embeddings pe
                       ON pe.person_id = p.id AND pe.embedding_profile = {profile}
                     WHERE p.deleted_at IS NULL AND pe.person_id IS NULL
                     ORDER BY p.updated_at DESC
                     LIMIT {remaining}"
                )
                .select_as::<IdRow>()
                .await?
            }
            EmbeddingEntity::Committee => {
                db::query!(
                    "SELECT c.id
                     FROM committees c
                     LEFT JOIN committee_embeddings ce
                       ON ce.committee_id = c.id AND ce.embedding_profile = {profile}
                     WHERE c.deleted_at IS NULL AND ce.committee_id IS NULL
                     ORDER BY c.updated_at DESC
                     LIMIT {remaining}"
                )
                .select_as::<IdRow>()
                .await?
            }
            EmbeddingEntity::CommitteeDecision => {
                db::query!(
                    "SELECT d.id
                     FROM committee_decisions d
                     INNER JOIN committees c ON c.id = d.committee_id AND c.deleted_at IS NULL
                     LEFT JOIN committee_decision_embeddings de
                       ON de.committee_decision_id = d.id AND de.embedding_profile = {profile}
                     WHERE d.deleted_at IS NULL AND de.committee_decision_id IS NULL
                     ORDER BY d.updated_at DESC
                     LIMIT {remaining}"
                )
                .select_as::<IdRow>()
                .await?
            }
            EmbeddingEntity::Kpi => {
                db::query!(
                    "SELECT k.id
                     FROM kpis k
                     LEFT JOIN kpi_embeddings ke
                       ON ke.kpi_id = k.id AND ke.embedding_profile = {profile}
                     WHERE k.deleted_at IS NULL AND ke.kpi_id IS NULL
                     ORDER BY k.updated_at DESC
                     LIMIT {remaining}"
                )
                .select_as::<IdRow>()
                .await?
            }
        };

        out.extend(rows.into_iter().map(|row| (entity, row.id)));
    }

    Ok(out)
}

/// Find embedded records whose linked committee or participant was updated after `embedded_at`.
/// Covers the entire database in 3 SQL queries (zero blind spots, zero N+1 full-table scans),
/// and refreshes `embedded_at` when a parent changed an unrelated field so the hash still matches.
async fn find_stale_linked_records(profile: &str, limit: usize) -> laravel::Result<Vec<(EmbeddingEntity, Uuid)>> {
    let notes_profile = note_profile(profile);
    let mut out = Vec::new();
    let now: Timestamp = laravel::now().into();
    let limit_i64 = i64::try_from(limit).unwrap_or(0);

    let checks: [(EmbeddingEntity, Vec<ExistingHashRow>); 3] = [
        (
            EmbeddingEntity::Task,
            db::query!(
                "SELECT te.task_id AS id, te.content_hash
                 FROM task_embeddings te
                 INNER JOIN tasks t ON t.id = te.task_id AND t.deleted_at IS NULL
                 INNER JOIN committees c ON c.id = t.committee_id
                 WHERE te.embedding_profile = {profile}
                   AND c.updated_at > te.embedded_at
                 LIMIT {limit_i64}"
            )
            .select_as::<ExistingHashRow>()
            .await?,
        ),
        (
            EmbeddingEntity::CommitteeDecision,
            db::query!(
                "SELECT de.committee_decision_id AS id, de.content_hash
                 FROM committee_decision_embeddings de
                 INNER JOIN committee_decisions d ON d.id = de.committee_decision_id AND d.deleted_at IS NULL
                 INNER JOIN committees c ON c.id = d.committee_id AND c.deleted_at IS NULL
                 WHERE de.embedding_profile = {profile}
                   AND c.updated_at > de.embedded_at
                 LIMIT {limit_i64}"
            )
            .select_as::<ExistingHashRow>()
            .await?,
        ),
        (
            EmbeddingEntity::Note,
            db::query!(
                "SELECT DISTINCT ON (nc.note_id) nc.note_id AS id, nc.content_hash
                 FROM note_chunks nc
                 INNER JOIN notes n ON n.id = nc.note_id AND n.deleted_at IS NULL
                 INNER JOIN note_person np ON np.note_id = n.id
                 INNER JOIN people p ON p.id = np.person_id
                 WHERE nc.embedding_profile = {notes_profile}
                   AND p.updated_at > nc.embedded_at
                 ORDER BY nc.note_id, nc.chunk_index ASC
                 LIMIT {limit_i64}"
            )
            .select_as::<ExistingHashRow>()
            .await?,
        ),
    ];

    for (entity, rows) in checks {
        for row in rows {
            if out.len() >= limit {
                break;
            }
            if let Some(rendered) = load_and_render(entity, row.id).await? {
                if rendered.content_hash() != row.content_hash {
                    out.push((entity, row.id));
                } else {
                    // Linked parent edited a non-indexed field (e.g. committee description): bump
                    // `embedded_at` locally so we don't re-verify this record every 15 minutes.
                    db::table(entity.table_name())
                        .filter(db::col(entity.id_column()).eq(row.id))
                        .update(values! { embedded_at: now })
                        .await?;
                }
            }
        }
    }

    Ok(out)
}

async fn is_up_to_date(entity: EmbeddingEntity, id: Uuid, profile: &str, content_hash: &str) -> laravel::Result<bool> {
    let existing = match entity {
        EmbeddingEntity::Task => {
            db::query!(
                "SELECT embedding_profile, content_hash FROM task_embeddings WHERE task_id = {id}"
            )
            .select_one_as::<ExistingStateRow>()
            .await?
        }
        EmbeddingEntity::Note => {
            db::query!(
                "SELECT embedding_profile, content_hash FROM note_chunks WHERE note_id = {id} ORDER BY chunk_index ASC LIMIT 1"
            )
            .select_one_as::<ExistingStateRow>()
            .await?
        }
        EmbeddingEntity::Person => {
            db::query!(
                "SELECT embedding_profile, content_hash FROM person_embeddings WHERE person_id = {id}"
            )
            .select_one_as::<ExistingStateRow>()
            .await?
        }
        EmbeddingEntity::Committee => {
            db::query!(
                "SELECT embedding_profile, content_hash FROM committee_embeddings WHERE committee_id = {id}"
            )
            .select_one_as::<ExistingStateRow>()
            .await?
        }
        EmbeddingEntity::CommitteeDecision => {
            db::query!(
                "SELECT embedding_profile, content_hash FROM committee_decision_embeddings WHERE committee_decision_id = {id}"
            )
            .select_one_as::<ExistingStateRow>()
            .await?
        }
        EmbeddingEntity::Kpi => {
            db::query!(
                "SELECT embedding_profile, content_hash FROM kpi_embeddings WHERE kpi_id = {id}"
            )
            .select_one_as::<ExistingStateRow>()
            .await?
        }
    };

    Ok(existing.is_some_and(|row| {
        let current = if entity == EmbeddingEntity::Note {
            row.embedding_profile == note_profile(profile)
        } else {
            row.embedding_profile == profile
        };
        current && row.content_hash == content_hash
    }))
}

async fn load_and_render(entity: EmbeddingEntity, id: Uuid) -> laravel::Result<Option<RenderedPayload>> {
    match entity {
        EmbeddingEntity::Task => {
            let Some(task) = Task::query()
                .filter(Task::id.eq(id) & Task::live())
                .with(Task::committee)
                .first()
                .await?
            else {
                return Ok(None);
            };
            let committee_name = task
                .committee
                .as_ref()
                .filter(|c| c.deleted_at.is_none())
                .map(|c| c.name.as_str());
            let text = embeddings::render_task(&task.title, task.description.as_deref(), committee_name);
            let content_hash = sha256_hex(&text);
            Ok(Some(RenderedPayload::Single {
                source_revision: task.revision,
                content_hash,
                text,
            }))
        }
        EmbeddingEntity::Note => {
            let Some(note) = Note::query()
                .filter(Note::id.eq(id) & Note::live())
                .with(Note::participants)
                .first()
                .await?
            else {
                return Ok(None);
            };
            let participant_names: Vec<String> = note.participants.iter().map(|p| p.name().to_owned()).collect();
            let rendered =
                embeddings::render_note_chunks(&note.title, &note.tags.0, note.content.as_deref(), &participant_names);
            Ok(Some(RenderedPayload::Note {
                content_hash: rendered.content_hash,
                chunks: rendered.chunks,
            }))
        }
        EmbeddingEntity::Person => {
            let Some(person) = Person::query()
                .filter(Person::id.eq(id) & Person::live())
                .first()
                .await?
            else {
                return Ok(None);
            };
            let text = embeddings::render_person(
                &person.full_name,
                person.display_name.as_deref(),
                person.role_title.as_deref(),
                person.organization.as_deref(),
            );
            let content_hash = sha256_hex(&text);
            Ok(Some(RenderedPayload::Single {
                source_revision: person.revision,
                content_hash,
                text,
            }))
        }
        EmbeddingEntity::Committee => {
            let Some(committee) = Committee::query()
                .filter(Committee::id.eq(id) & Committee::live())
                .first()
                .await?
            else {
                return Ok(None);
            };
            let text = embeddings::render_committee(
                &committee.name,
                committee.description.as_deref(),
                committee.ownership.as_deref(),
            );
            let content_hash = sha256_hex(&text);
            Ok(Some(RenderedPayload::Single {
                source_revision: committee.revision,
                content_hash,
                text,
            }))
        }
        EmbeddingEntity::CommitteeDecision => {
            let Some(decision) = CommitteeDecision::query()
                .filter(CommitteeDecision::id.eq(id) & CommitteeDecision::live())
                .with(CommitteeDecision::committee)
                .first()
                .await?
            else {
                return Ok(None);
            };
            if decision.committee.deleted_at.is_some() {
                return Ok(None);
            }
            let text = embeddings::render_committee_decision(
                &decision.reference_code,
                &decision.title,
                decision.rationale.as_deref(),
                Some(&decision.committee.name),
            );
            let content_hash = sha256_hex(&text);
            Ok(Some(RenderedPayload::Single {
                source_revision: decision.revision,
                content_hash,
                text,
            }))
        }
        EmbeddingEntity::Kpi => {
            let Some(kpi) = Kpi::query().filter(Kpi::id.eq(id) & Kpi::live()).first().await? else {
                return Ok(None);
            };
            let text = embeddings::render_kpi(&kpi.name, kpi.category.as_deref(), kpi.notes.as_deref());
            let content_hash = sha256_hex(&text);
            Ok(Some(RenderedPayload::Single {
                source_revision: kpi.revision,
                content_hash,
                text,
            }))
        }
    }
}

async fn remove_dirty_marker(entity_type: &str, entity_id: Uuid, snapshot_at: Timestamp) -> laravel::Result<()> {
    db::query!(
        "DELETE FROM embedding_dirty_records
         WHERE entity_type = {entity_type}
           AND entity_id = {entity_id}
           AND requested_at <= {snapshot_at}"
    )
    .delete()
    .await?;

    Ok(())
}

async fn run_reserved_micros(run_id: Uuid) -> laravel::Result<u64> {
    let reserved: i64 = db::query!("SELECT reserved_micros FROM ai_runs WHERE id = {run_id}")
        .scalar()
        .await?
        .unwrap_or(0);
    Ok(u64::try_from(reserved.max(0)).unwrap_or(0))
}
