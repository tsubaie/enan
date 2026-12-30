use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use laravel::process::Process;
use laravel::str::{self, Uuid};
use laravel::time::ToSpan;
use serde::Serialize;
use serde_json::json;

use crate::actions::{audit, settings};
use crate::config::filesystems::BACKUPS_DISK;
use crate::models::{AuditEntry, Backup, BackupFile, User};
use crate::support::digest::sha256_file;

const MANIFEST: &str = "manifest.json";
const DUMP: &str = "database.dump";
const DATABASE: &str = "db.sqlite";
const STAGING: &str = ".staging-";

/// ADMIN-B12: a backup as the page lists it.
#[derive(Debug, Serialize)]
pub struct BackupRow {
    pub id: String,
    pub created_at: laravel::time::Timestamp,
    pub bytes: u64,
}

/// Where backups are kept: the configured `backups` local disk (`BACKUP_DIR`).
pub fn dir() -> laravel::Result<PathBuf> {
    laravel::storage::disk(BACKUPS_DISK)?
        .path("")?
        .ok_or_else(|| laravel::Error::msg("The backups disk must be a local disk."))
}

/// ADMIN-B12: the backups in a folder, newest first. A folder whose manifest does not name it, or
/// whose files are not the size the manifest says, is not a backup and is never listed.
pub fn list(dir: &Path) -> Vec<Backup> {
    let mut backups: Vec<Backup> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| read(dir, entry.file_name().to_str()?))
        .collect();

    backups.sort_by_key(|backup| std::cmp::Reverse(backup.created_at));

    backups
}

pub fn rows(dir: &Path) -> Vec<BackupRow> {
    list(dir)
        .into_iter()
        .map(|backup| BackupRow {
            bytes: backup.files.values().map(|file| file.bytes).sum(),
            id: backup.id,
            created_at: backup.created_at,
        })
        .collect()
}

/// The backup in `dir/id`, when its manifest names that folder and the sizes agree.
pub fn read(dir: &Path, id: &str) -> Option<Backup> {
    // An id is a UUID, so it can never name a path outside the folder.
    id.parse::<Uuid>().ok()?;

    let folder = dir.join(id);
    let backup: Backup = serde_json::from_slice(&fs::read(folder.join(MANIFEST)).ok()?).ok()?;
    let sizes_agree = backup.files.iter().all(|(name, file)| {
        (name == DUMP || name == DATABASE)
            && fs::metadata(folder.join(name)).is_ok_and(|found| found.len() == file.bytes)
    });

    (backup.id == id && !backup.files.is_empty() && sizes_agree).then_some(backup)
}

/// ADMIN-B44: as `read`, and every file's checksum is the manifest's: what a download and a restore require.
pub fn verify(dir: &Path, id: &str) -> Option<Backup> {
    let backup = read(dir, id)?;
    let sums_agree = backup
        .files
        .iter()
        .all(|(name, file)| sha256_file(&dir.join(id).join(name)).is_ok_and(|sum| sum == file.sha256));

    sums_agree.then_some(backup)
}

/// ADMIN-B12: snapshots the database into a new backup, then keeps the newest `retention.backup_count`.
pub async fn create(dir: &Path) -> laravel::Result<Backup> {
    let id = str::uuid7().to_string();
    let staging = dir.join(format!("{STAGING}{id}"));

    clear_abandoned(dir);
    fs::create_dir_all(&staging)?;

    let snapshot = snapshot_database(&staging.join(DUMP)).await;

    let sealed = snapshot.and_then(|()| Ok(seal_file(&staging, &id, DUMP)?));

    // A backup that does not finish leaves nothing behind.
    let backup = match sealed.and_then(|backup| Ok(fs::rename(&staging, dir.join(&id)).map(|()| backup)?)) {
        Ok(backup) => backup,
        Err(error) => {
            let _ = fs::remove_dir_all(&staging);

            return Err(error);
        }
    };

    prune(dir, settings::whole("retention.backup_count").await?);

    Ok(backup)
}

/// ADMIN-B33: writes a consistent PostgreSQL custom-format dump at `target` using `pg_dump`
/// (or the local `postgres` Docker Compose service when `pg_dump` is not installed on the host).
pub async fn snapshot_database(target: &Path) -> laravel::Result<()> {
    let url = database_url("pg_dump")?;
    let pg = parse_postgres_url(&url)?;
    let file = target.to_string_lossy();

    let result = match Process::new([
        "pg_dump",
        "--format=custom",
        "--no-owner",
        "--no-privileges",
        "--file",
        file.as_ref(),
    ])
    .envs(pg.env.iter().map(|(k, v)| (*k, v.as_str())))
    .run()
    .await
    {
        Ok(result) => result,
        Err(error) if is_not_found(&error) => {
            let docker = Process::new(docker_pg_command(
                &pg,
                &["pg_dump", "--format=custom", "--no-owner", "--no-privileges"],
            ))
            .envs(pg.docker_env())
            .run()
            .await
            .map_err(|err| {
                if is_not_found(&err) {
                    laravel::Error::msg("pg_dump is not installed and docker is unavailable.")
                } else {
                    err
                }
            })?;

            if docker.failed() {
                return Err(laravel::Error::msg(format!(
                    "pg_dump failed: {}",
                    redact_secret(docker.error_output().trim(), &url, pg.password.as_deref())
                )));
            }

            fs::write(target, docker.output_bytes())?;

            return Ok(());
        }
        Err(error) => return Err(error),
    };

    if result.failed() {
        return Err(laravel::Error::msg(format!(
            "pg_dump failed: {}",
            redact_secret(result.error_output().trim(), &url, pg.password.as_deref())
        )));
    }

    Ok(())
}

/// ADMIN-B78: replaces the database with a verified backup, whichever release wrote it. The swap is
/// one transaction, so a restore that fails leaves the data as it was.
pub async fn restore_database(dir: &Path, id: &str) -> laravel::Result<()> {
    let Some(backup) = verify(dir, id) else {
        return Err(laravel::Error::msg("Backup not found or checksum verification failed."));
    };
    if !backup.files.contains_key(DUMP) {
        return Err(laravel::Error::msg("Backup does not contain a PostgreSQL dump file."));
    }

    let script = dir.join(format!("{STAGING}{id}.sql"));
    let restored = replace_database(&dir.join(id).join(DUMP), &script).await;
    let _ = fs::remove_file(&script);
    restored?;

    // The backup has the tables of the day it was taken; this release may have added some since.
    let migrated = Process::new([
        std::env::current_exe()?.as_os_str(),
        "migrate".as_ref(),
        "--force".as_ref(),
    ])
    .run()
    .await?;
    if migrated.failed() {
        return Err(laravel::Error::msg(format!(
            "The backup was restored, but its tables could not be brought up to date: {}",
            migrated.error_output().trim()
        )));
    }

    // A Redis cache outlives the restore, and a database one comes back as it was at the backup...
    laravel::cache::flush().await?;

    // SEARCH-B13: a backup taken on stock PostgreSQL 19 after the extension migration already ran
    // will not re-run that migration; enable `vector` and provision companion tables if available.
    if let Ok(conn) = laravel::db::default_connection() {
        match crate::support::pgvector::ensure_enabled_if_available(&conn).await {
            Ok(status) if status.enabled => {
                if let Err(error) = crate::support::pgvector::ensure_embedding_tables_on(&conn).await {
                    tracing::warn!(%error, "backup restored cleanly, but embedding tables could not be provisioned");
                }
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(%error, "backup restored cleanly, but pgvector could not be enabled");
            }
        }
    }

    Ok(())
}

/// MCP-B14: a backup can hold connections that were ended after it was taken, so they end in the same
/// transaction that brings them back. One from before there were connections has no such table.
pub const DISCONNECT_EVERYONE: &str = "DO $$ BEGIN IF to_regclass('public.oauth_grants') IS NOT NULL THEN \
    UPDATE public.oauth_grants SET revoked_at = now() WHERE revoked_at IS NULL; END IF; \
    IF to_regclass('public.personal_access_tokens') IS NOT NULL THEN \
    DELETE FROM public.personal_access_tokens; END IF; \
    IF to_regclass('public.app_sign_in_codes') IS NOT NULL THEN \
    DELETE FROM public.app_sign_in_codes; END IF; END $$";

/// ADMIN-B78, VOICE-B07: a backup taken mid-run must not leave stale in-flight AI runs holding monthly budget,
/// must cancel pending voice captures/uploads, bump `attempt_generation` so replayed queue messages are fenced,
/// and scrub already-expired private voice data before access.
pub const CANCEL_PENDING_AI_RUNS: &str = "DO $$ BEGIN \
    IF to_regclass('public.ai_runs') IS NOT NULL AND to_regclass('public.ai_budget_months') IS NOT NULL THEN \
        WITH cancelled AS ( \
            UPDATE public.ai_runs \
            SET status = 'cancelled', error_code = 'restored', settled_at = now(), updated_at = now() \
            WHERE status IN ('reserved', 'running') AND settled_at IS NULL \
            RETURNING budget_month, reserved_micros \
        ), \
        by_month AS ( \
            SELECT budget_month, SUM(reserved_micros)::BIGINT AS total_released \
            FROM cancelled \
            GROUP BY budget_month \
        ) \
        UPDATE public.ai_budget_months m \
        SET reserved_micros = GREATEST(0, m.reserved_micros - b.total_released), updated_at = now() \
        FROM by_month b \
        WHERE m.month = b.budget_month; \
    END IF; \
    IF to_regclass('public.voice_uploads') IS NOT NULL THEN \
        UPDATE public.voice_uploads \
        SET status = 'expired', updated_at = now() \
        WHERE status = 'open'; \
    END IF; \
    IF to_regclass('public.voice_captures') IS NOT NULL THEN \
        UPDATE public.voice_captures \
        SET status = 'cancelled', attempt_generation = attempt_generation + 1, error_code = 'restored', updated_at = now() \
        WHERE status IN ('pending_transcription', 'transcribing', 'transcribed', 'planning'); \
        UPDATE public.voice_captures \
        SET audio_path = NULL, audio_deleted_at = COALESCE(audio_deleted_at, now()), updated_at = now() \
        WHERE audio_expires_at IS NOT NULL AND audio_expires_at <= now() AND audio_deleted_at IS NULL; \
        UPDATE public.voice_captures \
        SET status = 'expired', transcript = NULL, transcript_segments = NULL, updated_at = now() \
        WHERE transcript_expires_at IS NOT NULL AND transcript_expires_at <= now() AND status <> 'expired'; \
    END IF; \
    IF to_regclass('public.ai_proposals') IS NOT NULL THEN \
        UPDATE public.ai_proposals \
        SET status = 'expired', updated_at = now() \
        WHERE status = 'pending' AND expires_at IS NOT NULL AND expires_at <= now(); \
    END IF; END $$";

/// Tables the backup does not know can point at ones it does, and `pg_restore --clean` then cannot
/// drop them. So the schema goes as a whole, and the dump is replayed as a script after it.
async fn replace_database(dump: &Path, script: &Path) -> laravel::Result<()> {
    let url = database_url("pg_restore")?;
    let pg = parse_postgres_url(&url)?;
    let (dump_path, script_path) = (dump.to_string_lossy(), script.to_string_lossy());

    let unpack = ["pg_restore", "--no-owner", "--no-privileges", "--file"];
    write_private(script, &[])?;
    let unpacked = run_pg(
        &pg,
        &url,
        &[&unpack[..], &[script_path.as_ref(), "--", dump_path.as_ref()]].concat(),
        &[&unpack[..], &["-"]].concat(),
        dump,
    )
    .await?;
    if let Some(sql) = unpacked {
        write_private(script, &sql)?;
    }

    let replay = [
        "psql",
        "--no-psqlrc",
        "--quiet",
        "--single-transaction",
        "--set",
        "ON_ERROR_STOP=1",
        // Dropping the schema otherwise lists every table in what an error is reported with.
        "--command",
        "SET client_min_messages = warning",
        "--command",
        "DROP SCHEMA public CASCADE",
        "--command",
        "CREATE SCHEMA public",
        "--file",
    ];
    run_pg(
        &pg,
        &url,
        &[
            &replay[..],
            &[
                script_path.as_ref(),
                "--command",
                DISCONNECT_EVERYONE,
                "--command",
                CANCEL_PENDING_AI_RUNS,
            ],
        ]
        .concat(),
        &[
            &replay[..],
            &[
                "-",
                "--command",
                DISCONNECT_EVERYONE,
                "--command",
                CANCEL_PENDING_AI_RUNS,
            ],
        ]
        .concat(),
        script,
    )
    .await?;

    Ok(())
}

/// Runs a PostgreSQL tool, or the one in the local Compose container when the host has none. The
/// container cannot see the host's files, so it reads `input` and its output is returned.
async fn run_pg(
    pg: &PgConnection,
    url: &str,
    command: &[&str],
    in_container: &[&str],
    input: &Path,
) -> laravel::Result<Option<Vec<u8>>> {
    let tool = command[0];
    let on_host = Process::new(command)
        .envs(pg.env.iter().map(|(key, value)| (*key, value.as_str())))
        .run()
        .await;
    let (result, contained) = match on_host {
        Err(error) if is_not_found(&error) => {
            let result = Process::new(docker_pg_command(pg, in_container))
                .envs(pg.docker_env())
                .input(fs::read(input)?)
                .run()
                .await
                .map_err(|error| match is_not_found(&error) {
                    true => laravel::Error::msg(format!("{tool} is not installed and docker is unavailable.")),
                    false => error,
                })?;

            (result, true)
        }
        result => (result?, false),
    };

    if result.failed() {
        return Err(laravel::Error::msg(format!(
            "{tool} failed: {}",
            redact_secret(result.error_output().trim(), url, pg.password.as_deref())
        )));
    }

    Ok(contained.then(|| result.output_bytes().to_vec()))
}

struct PgConnection {
    env: Vec<(&'static str, String)>,
    password: Option<String>,
}

impl PgConnection {
    /// Env vars passed into the `postgres` container (omits host/port so it connects over local socket).
    fn docker_env(&self) -> Vec<(&'static str, &str)> {
        self.env
            .iter()
            .filter(|(key, _)| matches!(*key, "PGUSER" | "PGPASSWORD" | "PGDATABASE"))
            .map(|(key, value)| (*key, value.as_str()))
            .collect()
    }
}

fn docker_pg_command(pg: &PgConnection, tool_args: &[&str]) -> Vec<String> {
    let mut args = vec![
        "docker".to_owned(),
        "compose".to_owned(),
        "exec".to_owned(),
        "-T".to_owned(),
    ];

    // Passing `-e VAR` without `=value` forwards the value from the process env without exposing it in argv.
    for (key, _) in pg.docker_env() {
        args.push("-e".to_owned());
        args.push(key.to_owned());
    }
    args.push("postgres".to_owned());
    args.extend(tool_args.iter().map(|arg| (*arg).to_owned()));
    args
}

/// Parses a `postgres://` or `postgresql://` URL into `PG*` env vars so credentials never appear in argv.
fn parse_postgres_url(url: &str) -> laravel::Result<PgConnection> {
    let rest = url
        .strip_prefix("postgres://")
        .or_else(|| url.strip_prefix("postgresql://"))
        .ok_or_else(|| laravel::Error::msg("DATABASE_URL must use postgres:// or postgresql://."))?;
    let (before_query, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (authority, path) = before_query.split_once('/').unwrap_or((before_query, ""));
    let database = percent_decode(path.trim_start_matches('/'));

    if database.is_empty() {
        return Err(laravel::Error::msg("DATABASE_URL is missing a database name."));
    }

    let mut env = vec![("PGDATABASE", database)];
    let mut password = None;
    let host_port = match authority.rsplit_once('@') {
        Some((userinfo, host_port)) => {
            let (user, pass) = match userinfo.split_once(':') {
                Some((user, pass)) => (user, Some(percent_decode(pass))),
                None => (userinfo, None),
            };
            if !user.is_empty() {
                env.push(("PGUSER", percent_decode(user)));
            }
            if let Some(pass) = pass {
                env.push(("PGPASSWORD", pass.clone()));
                password = Some(pass);
            }
            host_port
        }
        None => authority,
    };

    let (host, port) = if let Some(bracketed) = host_port.strip_prefix('[') {
        match bracketed.split_once(']') {
            Some((host, after)) => (host, after.strip_prefix(':').filter(|p| !p.is_empty())),
            None => (host_port, None),
        }
    } else {
        match host_port.rsplit_once(':') {
            Some((host, port)) if !port.is_empty() => (host, Some(port)),
            _ => (host_port, None),
        }
    };

    if !host.is_empty() {
        env.push(("PGHOST", percent_decode(host)));
    }
    if let Some(port) = port {
        env.push(("PGPORT", port.to_owned()));
    }
    for pair in query.split('&') {
        if let Some((key, value)) = pair.split_once('=')
            && key == "sslmode"
            && !value.is_empty()
        {
            env.push(("PGSSLMODE", percent_decode(value)));
        }
    }

    Ok(PgConnection { env, password })
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }

    String::from_utf8_lossy(&out).into_owned()
}

fn redact_secret(text: &str, url: &str, password: Option<&str>) -> String {
    let mut cleaned = text.replace(url, "[redacted]");
    if let Some(password) = password.filter(|pass| !pass.is_empty()) {
        cleaned = cleaned.replace(password, "[redacted]");
    }
    cleaned
}

fn database_url(tool: &str) -> laravel::Result<String> {
    let database = &laravel::config().database;

    match database.connections.get(&database.default).map(|conn| &conn.source) {
        Some(laravel::config::database::Source::Url(url)) => Ok(url.clone()),
        _ => Err(laravel::Error::msg(format!(
            "DATABASE_URL is not set; cannot run {tool}."
        ))),
    }
}

fn is_not_found(error: &laravel::Error) -> bool {
    error
        .downcast_ref::<io::Error>()
        .is_some_and(|e| e.kind() == ErrorKind::NotFound)
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    file.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::write(path, bytes)
}

/// A backup or restore stopped in the middle leaves its staging: a whole copy of the database nothing
/// lists or prunes. One older than an hour belongs to nothing still running.
pub fn clear_abandoned(dir: &Path) {
    let abandoned = |entry: &fs::DirEntry| {
        entry.file_name().to_string_lossy().starts_with(STAGING)
            && entry
                .metadata()
                .and_then(|found| found.modified())
                .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > Duration::from_secs(3600)))
    };

    for entry in fs::read_dir(dir).into_iter().flatten().flatten().filter(abandoned) {
        let path = entry.path();
        // A backup leaves a folder, a restore the script it was replaying.
        let _ = match path.is_dir() {
            true => fs::remove_dir_all(path),
            false => fs::remove_file(path),
        };
    }
}

/// Writes the manifest for the database file in `folder`, naming the backup `id`.
pub fn seal(folder: &Path, id: &str) -> std::io::Result<Backup> {
    seal_file(folder, id, DATABASE)
}

fn seal_file(folder: &Path, id: &str, filename: &str) -> std::io::Result<Backup> {
    let file = folder.join(filename);
    let backup = Backup {
        id: id.to_owned(),
        created_at: laravel::now().timestamp(),
        files: BTreeMap::from([(
            filename.to_owned(),
            BackupFile {
                bytes: fs::metadata(&file)?.len(),
                sha256: sha256_file(&file)?,
            },
        )]),
    };

    fs::write(folder.join(MANIFEST), serde_json::to_vec_pretty(&backup)?)?;

    Ok(backup)
}

/// ADMIN-B12: keeps the newest `keep` backups; 0 keeps all (ADMIN-B48). Only folders that read as
/// backups are counted or deleted.
pub fn prune(dir: &Path, keep: u64) -> usize {
    if keep == 0 {
        return 0;
    }

    list(dir)
        .into_iter()
        .skip(usize::try_from(keep).unwrap_or(usize::MAX))
        .filter(|backup| fs::remove_dir_all(dir.join(&backup.id)).is_ok())
        .count()
}

/// ADMIN-B12: removes a backup's folder for good. `false` when the folder is not a backup.
pub async fn delete(actor: &User, dir: &Path, id: &str) -> laravel::Result<bool> {
    if read(dir, id).is_none() {
        return Ok(false);
    }

    // The folder goes first, so the log never says deleted of a backup that is still there.
    fs::remove_dir_all(dir.join(id))?;
    audit::record_change(
        Some(actor),
        "backup.deleted",
        AuditEntry::WORKSPACE,
        json!({ "id": id }),
    )
    .await?;

    Ok(true)
}

const IN_PROGRESS: &str = "backups:in_progress";

/// ADMIN-B12: marks a backup as queued or running; `false` when one already is. The lifetime only
/// matters when a worker dies mid-backup...
pub async fn claim() -> laravel::Result<bool> {
    laravel::cache::add(IN_PROGRESS, true, 1.hour()).await
}

/// ADMIN-B12: whether a backup is queued or running.
pub async fn in_progress() -> laravel::Result<bool> {
    laravel::cache::has(IN_PROGRESS).await
}

pub async fn finished() -> laravel::Result<()> {
    laravel::cache::forget(IN_PROGRESS).await.map(drop)
}

/// ADMIN-B44: the backup's folder as one archive, only when it verifies as a restore would require.
/// shortcut: built in memory, which suits a workspace-sized SQLite file; stream it when one outgrows memory.
pub async fn archive(actor: &User, dir: &Path, id: &str) -> laravel::Result<Option<Vec<u8>>> {
    let Some(backup) = verify(dir, id) else {
        return Ok(None);
    };
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();

    for name in backup.files.keys().map(String::as_str).chain([MANIFEST]) {
        zip.start_file(name, options).map_err(std::io::Error::other)?;
        zip.write_all(&fs::read(dir.join(id).join(name))?)?;
    }

    let bytes = zip.finish().map_err(std::io::Error::other)?.into_inner();

    audit::record_change(
        Some(actor),
        "backup.downloaded",
        AuditEntry::WORKSPACE,
        json!({ "id": id }),
    )
    .await?;

    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postgres_url_parses_into_env_vars_and_redacts_secrets() {
        let url = "postgres://enan:s3cr%40t%3Apass@db.internal:5433/enan_prod?sslmode=require";
        let pg = parse_postgres_url(url).expect("valid postgres url");

        assert!(pg.env.contains(&("PGDATABASE", "enan_prod".to_owned())));
        assert_eq!(pg.password.as_deref(), Some("s3cr@t:pass"));
        assert!(pg.env.contains(&("PGHOST", "db.internal".to_owned())));
        assert!(pg.env.contains(&("PGPORT", "5433".to_owned())));
        assert!(pg.env.contains(&("PGUSER", "enan".to_owned())));
        assert!(pg.env.contains(&("PGPASSWORD", "s3cr@t:pass".to_owned())));
        assert!(pg.env.contains(&("PGDATABASE", "enan_prod".to_owned())));
        assert!(pg.env.contains(&("PGSSLMODE", "require".to_owned())));

        let cleaned = redact_secret(
            &format!("connection failed for {url} (password s3cr@t:pass)"),
            url,
            pg.password.as_deref(),
        );
        assert!(!cleaned.contains("s3cr@t:pass"));
        assert!(!cleaned.contains("s3cr%40t%3Apass"));
    }

    #[test]
    fn postgres_url_handles_ipv6_and_rejects_missing_db() {
        let pg = parse_postgres_url("postgresql://enan@[::1]:5432/enan").expect("ipv6 url");
        assert!(pg.env.contains(&("PGHOST", "::1".to_owned())));
        assert!(pg.env.contains(&("PGPORT", "5432".to_owned())));
        assert_eq!(pg.password, None);

        assert!(parse_postgres_url("postgres://enan@localhost/").is_err());
        assert!(parse_postgres_url("sqlite://app.db").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn write_private_sets_owner_only_permissions_even_on_existing_files() {
        use std::os::unix::fs::PermissionsExt;

        let path = std::env::temp_dir().join(format!("enan-write-private-{}.sql", str::uuid7()));
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

        write_private(&path, b"secret").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let _ = fs::remove_file(&path);

        assert_eq!(mode, 0o600);
    }
}
