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

/// Companion vector tables for all six indexed modules (#187 Stage 3).
/// Kept out of core entity tables so non-pgvector `ADMIN-B56` installs and `SELECT *` reads stay untouched.
const EMBEDDING_TABLE_DDL: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS task_embeddings (
        task_id UUID PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,
        embedding vector(1024) NOT NULL,
        embedding_profile TEXT NOT NULL,
        content_hash CHAR(64) NOT NULL,
        source_revision BIGINT NOT NULL,
        embedded_at TIMESTAMPTZ NOT NULL
    )",
    "CREATE INDEX IF NOT EXISTS task_embeddings_profile_idx ON task_embeddings (embedding_profile)",
    "CREATE TABLE IF NOT EXISTS person_embeddings (
        person_id UUID PRIMARY KEY REFERENCES people(id) ON DELETE CASCADE,
        embedding vector(1024) NOT NULL,
        embedding_profile TEXT NOT NULL,
        content_hash CHAR(64) NOT NULL,
        source_revision BIGINT NOT NULL,
        embedded_at TIMESTAMPTZ NOT NULL
    )",
    "CREATE INDEX IF NOT EXISTS person_embeddings_profile_idx ON person_embeddings (embedding_profile)",
    "CREATE TABLE IF NOT EXISTS committee_embeddings (
        committee_id UUID PRIMARY KEY REFERENCES committees(id) ON DELETE CASCADE,
        embedding vector(1024) NOT NULL,
        embedding_profile TEXT NOT NULL,
        content_hash CHAR(64) NOT NULL,
        source_revision BIGINT NOT NULL,
        embedded_at TIMESTAMPTZ NOT NULL
    )",
    "CREATE INDEX IF NOT EXISTS committee_embeddings_profile_idx ON committee_embeddings (embedding_profile)",
    "CREATE TABLE IF NOT EXISTS committee_decision_embeddings (
        committee_decision_id UUID PRIMARY KEY REFERENCES committee_decisions(id) ON DELETE CASCADE,
        embedding vector(1024) NOT NULL,
        embedding_profile TEXT NOT NULL,
        content_hash CHAR(64) NOT NULL,
        source_revision BIGINT NOT NULL,
        embedded_at TIMESTAMPTZ NOT NULL
    )",
    "CREATE INDEX IF NOT EXISTS committee_decision_embeddings_profile_idx ON committee_decision_embeddings (embedding_profile)",
    "CREATE TABLE IF NOT EXISTS kpi_embeddings (
        kpi_id UUID PRIMARY KEY REFERENCES kpis(id) ON DELETE CASCADE,
        embedding vector(1024) NOT NULL,
        embedding_profile TEXT NOT NULL,
        content_hash CHAR(64) NOT NULL,
        source_revision BIGINT NOT NULL,
        embedded_at TIMESTAMPTZ NOT NULL
    )",
    "CREATE INDEX IF NOT EXISTS kpi_embeddings_profile_idx ON kpi_embeddings (embedding_profile)",
    "CREATE TABLE IF NOT EXISTS note_chunks (
        id UUID PRIMARY KEY,
        note_id UUID NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
        chunk_index INTEGER NOT NULL,
        char_start INTEGER NOT NULL,
        char_end INTEGER NOT NULL,
        content_hash CHAR(64) NOT NULL,
        embedding_profile TEXT NOT NULL,
        embedding vector(1024) NOT NULL,
        embedded_at TIMESTAMPTZ NOT NULL,
        UNIQUE (note_id, chunk_index)
    )",
    "CREATE INDEX IF NOT EXISTS note_chunks_profile_note_idx ON note_chunks (embedding_profile, note_id)",
];

/// Idempotently provision all six companion `pgvector` tables once `vector` is enabled.
/// Returns `Ok(false)` cleanly on stock PostgreSQL without `pgvector` (`ADMIN-B56`).
pub async fn ensure_embedding_tables_on(conn: &Connection) -> laravel::Result<bool> {
    let status = status_on(conn).await?;
    if !status.enabled {
        return Ok(false);
    }

    for sql in EMBEDDING_TABLE_DDL {
        conn.query(*sql).statement().await?;
    }

    Ok(true)
}

/// Whether the companion `pgvector` embedding tables exist in the current database.
pub async fn embedding_tables_ready_on(conn: &Connection) -> laravel::Result<bool> {
    if conn.driver() != Driver::Postgres {
        return Ok(false);
    }

    let ready: Option<bool> = conn
        .query(
            "SELECT to_regclass('public.task_embeddings') IS NOT NULL
                AND to_regclass('public.note_chunks') IS NOT NULL
                AND to_regclass('public.person_embeddings') IS NOT NULL
                AND to_regclass('public.committee_embeddings') IS NOT NULL
                AND to_regclass('public.committee_decision_embeddings') IS NOT NULL
                AND to_regclass('public.kpi_embeddings') IS NOT NULL",
        )
        .scalar()
        .await?;

    Ok(ready.unwrap_or(false))
}

fn is_insufficient_privilege(error: &laravel::Error) -> bool {
    matches!(
        error.downcast_ref::<DatabaseError>(),
        Some(DatabaseError::Database(server)) if server.code.as_deref() == Some("42501")
    )
}
