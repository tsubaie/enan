use laravel::db::{self, Connection, Driver, Transaction};
use serde::Serialize;

/// Availability and activation state of the PostgreSQL `pgvector` extension (`SEARCH-B13`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PgVectorStatus {
    /// Whether the PostgreSQL server ships the `vector` extension (`pg_available_extensions`).
    pub available: bool,
    /// Whether the `vector` extension is enabled in the current database.
    pub enabled: bool,
    /// Installed extension version in this database (e.g. `"0.8.2"`), when enabled.
    pub installed_version: Option<String>,
    /// Default available version on the server, when available.
    pub available_version: Option<String>,
}

impl PgVectorStatus {
    pub const fn unavailable() -> Self {
        Self {
            available: false,
            enabled: false,
            installed_version: None,
            available_version: None,
        }
    }

    pub fn from_extension_row(row: Option<(Option<String>, Option<String>)>) -> Self {
        match row {
            None => Self::unavailable(),
            Some((available_version, installed_version)) => Self {
                available: true,
                enabled: installed_version.is_some(),
                installed_version,
                available_version,
            },
        }
    }
}

#[derive(db::FromRow)]
struct ExtensionRow {
    default_version: Option<String>,
    installed_version: Option<String>,
}

const EXTENSION_STATUS_SQL: &str =
    "SELECT default_version, installed_version FROM pg_available_extensions WHERE name = 'vector'";

/// Inspect `pgvector` availability and activation on the default database connection.
pub async fn status() -> laravel::Result<PgVectorStatus> {
    status_on(&db::default_connection()?).await
}

/// Inspect `pgvector` availability and activation on a specific connection.
pub async fn status_on(conn: &Connection) -> laravel::Result<PgVectorStatus> {
    if conn.driver() != Driver::Postgres {
        return Ok(PgVectorStatus::unavailable());
    }

    let row = conn.query(EXTENSION_STATUS_SQL).select_one_as::<ExtensionRow>().await?;

    Ok(PgVectorStatus::from_extension_row(
        row.map(|ext| (ext.default_version, ext.installed_version)),
    ))
}

/// Inspect `pgvector` availability and activation inside an open database transaction.
pub async fn status_in(tx: &mut Transaction<'_>) -> laravel::Result<PgVectorStatus> {
    if tx.driver() != Driver::Postgres {
        return Ok(PgVectorStatus::unavailable());
    }

    let row = tx.query(EXTENSION_STATUS_SQL).select_one_as::<ExtensionRow>().await?;

    Ok(PgVectorStatus::from_extension_row(
        row.map(|ext| (ext.default_version, ext.installed_version)),
    ))
}

/// Return whether `pgvector` is currently enabled in the default database.
pub async fn is_enabled() -> laravel::Result<bool> {
    Ok(status().await?.enabled)
}

/// Enable `pgvector` on `conn` if the PostgreSQL server makes it available and it is not enabled yet.
/// Returns cleanly without failing when running on stock PostgreSQL without `pgvector` (`ADMIN-B56`).
pub async fn ensure_enabled_if_available(conn: &Connection) -> laravel::Result<PgVectorStatus> {
    let current = status_on(conn).await?;
    if !current.available || current.enabled {
        return Ok(current);
    }

    conn.schema().ensure_vector_extension().await?;

    status_on(conn).await
}

/// Enable `pgvector` inside a migration transaction only when the server makes it available (`SEARCH-B13`).
pub async fn ensure_enabled_in_tx(tx: &mut Transaction<'_>) -> laravel::Result<PgVectorStatus> {
    let current = status_in(tx).await?;
    if !current.available || current.enabled {
        return Ok(current);
    }

    tx.schema().ensure_vector_extension().await?;

    status_in(tx).await
}
