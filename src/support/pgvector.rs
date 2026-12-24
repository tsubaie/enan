use laravel::db::{self, Connection, DatabaseError, Driver};

/// Availability and activation state of the PostgreSQL `pgvector` extension (`SEARCH-B13`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PgVectorStatus {
    /// Whether the PostgreSQL server ships the `vector` extension (`pg_available_extensions`).
    pub available: bool,
    /// Whether the `vector` extension is enabled in the current database.
    pub enabled: bool,
}

impl PgVectorStatus {
    pub const fn from_extension_row(row: Option<Option<&str>>) -> Self {
        match row {
            None => Self {
                available: false,
                enabled: false,
            },
            Some(installed_version) => Self {
                available: true,
                enabled: installed_version.is_some(),
            },
        }
    }
}

#[derive(db::FromRow)]
struct ExtensionRow {
    installed_version: Option<String>,
}

const EXTENSION_STATUS_SQL: &str = "SELECT installed_version FROM pg_available_extensions WHERE name = 'vector'";

/// Inspect `pgvector` availability and activation on a specific connection.
pub async fn status_on(conn: &Connection) -> laravel::Result<PgVectorStatus> {
    if conn.driver() != Driver::Postgres {
        return Ok(PgVectorStatus::from_extension_row(None));
    }

    let row = conn.query(EXTENSION_STATUS_SQL).select_one_as::<ExtensionRow>().await?;

    Ok(PgVectorStatus::from_extension_row(
        row.as_ref().map(|ext| ext.installed_version.as_deref()),
    ))
}

/// Enable `pgvector` on `conn` when the server provides it and the connected role is allowed to.
/// Returns cleanly on stock PostgreSQL without `pgvector` (`ADMIN-B56`) or when a non-superuser role
/// lacks `CREATE EXTENSION` privilege (`SQLSTATE 42501`).
pub async fn ensure_enabled_if_available(conn: &Connection) -> laravel::Result<PgVectorStatus> {
    let current = status_on(conn).await?;
    if !current.available || current.enabled {
        return Ok(current);
    }

    match conn.schema().ensure_vector_extension().await {
        Ok(()) => status_on(conn).await,
        Err(error) if is_insufficient_privilege(&error) => {
            tracing::warn!(%error, "pgvector is available on PostgreSQL but this role cannot enable it");
            Ok(current)
        }
        Err(error) => Err(error),
    }
}

fn is_insufficient_privilege(error: &laravel::Error) -> bool {
    matches!(
        error.downcast_ref::<DatabaseError>(),
        Some(DatabaseError::Database(server)) if server.code.as_deref() == Some("42501")
    )
}
