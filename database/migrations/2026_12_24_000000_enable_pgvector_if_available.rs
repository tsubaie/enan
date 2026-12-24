use laravel::db::Transaction;

/// SEARCH-B13: enable `pgvector` when the PostgreSQL server ships it, while allowing existing
/// `ADMIN-B56` installations still on stock `postgres:19` to migrate and boot cleanly.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    crate::support::pgvector::ensure_enabled_in_tx(tx).await?;

    Ok(())
}
