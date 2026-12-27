use laravel::queue::{Queueable, job};
use laravel::str::Uuid;

use crate::actions::embeddings::{self, BatchOutcome, DirtyTarget};

/// Free batch planner: picks up opaque dirty IDs, reserves budget (`AI-B04`), and dispatches `EmbedRecordBatch`.
#[derive(Queueable)]
pub struct PlanEmbeddingBatch;

#[job(unique)]
impl PlanEmbeddingBatch {
    pub async fn handle(self) -> laravel::Result<()> {
        crate::actions::search::aliases::schedule().await?;
        let _ = embeddings::plan_dirty_batch().await?;
        Ok(())
    }
}

/// Paid embedding batch worker carrying strictly opaque IDs and a pre-reserved `run_id` (`AI-B04`, `AI-B10`).
#[derive(Queueable)]
pub struct EmbedRecordBatch {
    pub run_id: Uuid,
    pub capability: String,
    pub expected_profile: String,
    pub items: Vec<DirtyTarget>,
}

#[job]
impl EmbedRecordBatch {
    pub async fn handle(self) -> laravel::Result<()> {
        let outcome =
            embeddings::execute_batch(self.run_id, &self.capability, &self.expected_profile, &self.items).await?;

        if let BatchOutcome::Completed { .. } = outcome {
            if self.capability == "embedding_index" && embeddings::has_dirty_records().await? {
                let _ = PlanEmbeddingBatch.dispatch().await?;
            } else if self.capability == "embedding_backfill"
                && embeddings::has_unindexed_records(&self.expected_profile).await?
            {
                let _ = BackfillEmbeddings.dispatch().await?;
            }
        }

        Ok(())
    }
}

/// Bulk backfill planner triggered when semantic search is enabled, re-approved, or resumed.
#[derive(Queueable)]
pub struct BackfillEmbeddings;

#[job(unique)]
impl BackfillEmbeddings {
    pub async fn handle(self) -> laravel::Result<()> {
        let _ = embeddings::plan_backfill_batch().await?;
        Ok(())
    }
}

/// Scheduled reconciliation sweep for trashed orphans, missed dirty events, and renamed linked fields.
#[derive(Queueable)]
pub struct ReconcileEmbeddings;

#[job(unique)]
impl ReconcileEmbeddings {
    pub async fn handle(self) -> laravel::Result<()> {
        crate::actions::search::aliases::reconcile().await?;
        let _ = embeddings::reconcile_embeddings().await?;
        Ok(())
    }
}

#[derive(Queueable)]
pub struct PlanSearchAliases;

#[job(unique)]
impl PlanSearchAliases {
    pub async fn handle(self) -> laravel::Result<()> {
        crate::actions::search::aliases::plan().await
    }
}

#[derive(Queueable)]
pub struct IndexSearchAliases {
    pub entity_type: String,
    pub entity_id: Uuid,
    pub profile: String,
    pub continue_batch: bool,
}

#[job(unique)]
impl IndexSearchAliases {
    fn unique_id(&self) -> String {
        format!("{}:{}:{}", self.profile, self.entity_type, self.entity_id)
    }

    pub async fn handle(self) -> laravel::Result<()> {
        if crate::actions::search::aliases::index(&self).await? && self.continue_batch {
            PlanSearchAliases.dispatch().await?;
        }
        Ok(())
    }
}
