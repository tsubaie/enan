use laravel::db::Connection;

/// Stage 3 (#187): create the opaque dirty-record queue table on every PostgreSQL install and
/// provision the six companion `pgvector` tables when `vector` is enabled. Installations that
/// upgrade PostgreSQL to `pgvector` later provision the companion tables idempotently on enable,
/// restore, or `embeddings:backfill`.
pub async fn migrate(db: &Connection) -> laravel::Result<()> {
    db.query(
        "CREATE TABLE IF NOT EXISTS embedding_dirty_records (
            entity_type TEXT NOT NULL,
            entity_id UUID NOT NULL,
            requested_at TIMESTAMPTZ NOT NULL,
            claimed_until TIMESTAMPTZ,
            PRIMARY KEY (entity_type, entity_id)
        )",
    )
    .statement()
    .await?;

    db.query("ALTER TABLE embedding_dirty_records ADD COLUMN IF NOT EXISTS claimed_until TIMESTAMPTZ")
        .statement()
        .await?;

    db.query(
        "CREATE INDEX IF NOT EXISTS embedding_dirty_records_requested_at_idx
         ON embedding_dirty_records (requested_at)",
    )
    .statement()
    .await?;

    let _ = crate::support::pgvector::ensure_embedding_tables_on(db).await?;

    Ok(())
}
