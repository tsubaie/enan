use laravel::db::Connection;

/// SEARCH-B13: enable `pgvector` when the PostgreSQL server ships it, while allowing existing
/// `ADMIN-B56` installations on stock `postgres:19` or non-superuser roles to migrate and boot cleanly.
pub async fn migrate(db: &Connection) -> laravel::Result<()> {
    crate::support::pgvector::ensure_enabled_if_available(db).await?;

    Ok(())
}
