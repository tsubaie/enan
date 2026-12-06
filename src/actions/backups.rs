use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use laravel::process::{self, Process};
use laravel::str::{self, Uuid};
use serde::Serialize;
use serde_json::json;

use crate::actions::{audit, settings};
use crate::config::services::Operations;
use crate::models::{AuditEntry, Backup, BackupFile, QueuedJob, User};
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

/// Where backups are kept: `BACKUP_DIR`.
pub fn dir() -> PathBuf {
    PathBuf::from(&laravel::config().section::<Operations>().backup_dir)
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
    let file = target.to_string_lossy();

    let result = match process::run([
        "pg_dump",
        "--format=custom",
        "--no-owner",
        "--no-privileges",
        "--file",
        file.as_ref(),
        url.as_str(),
    ])
    .await
    {
        Ok(result) => result,
        Err(error) if is_not_found(&error) => {
            let docker = process::run([
                "docker",
                "compose",
                "exec",
                "-T",
                "postgres",
                "pg_dump",
                "--format=custom",
                "--no-owner",
                "--no-privileges",
                url.as_str(),
            ])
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
                    docker.error_output().trim()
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
            result.error_output().trim()
        )));
    }

    Ok(())
}

/// Restores a verified PostgreSQL backup using `pg_restore` (falling back to the local Docker Compose
/// `postgres` container when `pg_restore` is not installed on the host).
pub async fn restore_database(dir: &Path, id: &str) -> laravel::Result<()> {
    let Some(backup) = verify(dir, id) else {
        return Err(laravel::Error::msg("Backup not found or checksum verification failed."));
    };
    if !backup.files.contains_key(DUMP) {
        return Err(laravel::Error::msg("Backup does not contain a PostgreSQL dump file."));
    }

    let url = database_url("pg_restore")?;
    let dump = dir.join(id).join(DUMP);
    let dump_path = dump.to_string_lossy();

    let result = match process::run([
        "pg_restore",
        "--clean",
        "--if-exists",
        "--no-owner",
        "--no-privileges",
        "--dbname",
        url.as_str(),
        dump_path.as_ref(),
    ])
    .await
    {
        Ok(result) => result,
        Err(error) if is_not_found(&error) => Process::new([
            "docker",
            "compose",
            "exec",
            "-T",
            "postgres",
            "pg_restore",
            "--clean",
            "--if-exists",
            "--no-owner",
            "--no-privileges",
            "--dbname",
            url.as_str(),
        ])
        .input(fs::read(&dump)?)
        .run()
        .await
        .map_err(|err| {
            if is_not_found(&err) {
                laravel::Error::msg("pg_restore is not installed and docker is unavailable.")
            } else {
                err
            }
        })?,
        Err(error) => return Err(error),
    };

    if result.failed() {
        return Err(laravel::Error::msg(format!(
            "pg_restore failed: {}",
            result.error_output().trim()
        )));
    }

    Ok(())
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

/// A worker stopped in the middle of a backup leaves its staging folder: a whole copy of the database
/// nothing lists or prunes. One older than an hour belongs to no backup still being written.
pub fn clear_abandoned(dir: &Path) {
    let abandoned = |entry: &fs::DirEntry| {
        entry.file_name().to_string_lossy().starts_with(STAGING)
            && entry
                .metadata()
                .and_then(|found| found.modified())
                .is_ok_and(|at| at.elapsed().is_ok_and(|age| age > Duration::from_secs(3600)))
    };

    for entry in fs::read_dir(dir).into_iter().flatten().flatten().filter(abandoned) {
        let _ = fs::remove_dir_all(entry.path());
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

/// ADMIN-B12: whether a backup job is currently queued or running.
pub async fn in_progress() -> laravel::Result<bool> {
    QueuedJob::query()
        .filter(QueuedJob::payload.like("%CreateBackup%"))
        .exists()
        .await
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
