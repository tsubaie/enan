use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use laravel::db::{self, AnyConnection};
use laravel::str::{self, Uuid};
use serde::Serialize;
use serde_json::json;

use crate::actions::{audit, settings};
use crate::config::services::Operations;
use crate::models::{AuditEntry, Backup, BackupFile, User};
use crate::support::digest::sha256_file;

const MANIFEST: &str = "manifest.json";
const DATABASE: &str = "db.sqlite";
/// What a backup or a restore says until both are rebuilt on PostgreSQL's own tools.
pub const UNAVAILABLE: &str = "Backup and restore are not available on PostgreSQL yet.";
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
        name == DATABASE && fs::metadata(folder.join(name)).is_ok_and(|found| found.len() == file.bytes)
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

    let snapshot = snapshot(db::default_connection()?, &staging.join(DATABASE)).await;

    let sealed = snapshot.and_then(|()| Ok(seal(&staging, &id)?));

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

/// ADMIN-B33: a consistent copy of the connection's database at `target`, while the application keeps running.
// shortcut: no snapshot on PostgreSQL yet, so a backup fails with this message; `pg_dump` replaces it in the backup rework.
pub async fn snapshot(_connection: AnyConnection, _target: &Path) -> laravel::Result<()> {
    Err(laravel::Error::msg(UNAVAILABLE))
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
    let file = folder.join(DATABASE);
    let backup = Backup {
        id: id.to_owned(),
        created_at: laravel::now().timestamp(),
        files: BTreeMap::from([(
            DATABASE.to_owned(),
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

/// What `restore` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Restored {
    Done,
    /// The folder does not verify as a backup.
    NotABackup,
    /// The database at the target is open: the application is still running.
    InUse,
}

/// ADMIN-B13: puts a verified backup's database at `target`, written beside it and renamed over
/// it, so a failure leaves the database that was there, and the one replaced is kept beside it as
/// `<target>.replaced`. The application must not be running: SQLite keeps `<target>-shm` while any
/// connection is open, so a target that has one is refused unless `force` says it is left from a crash.
pub fn restore(dir: &Path, id: &str, target: &Path, force: bool) -> std::io::Result<Restored> {
    if verify(dir, id).is_none() {
        return Ok(Restored::NotABackup);
    }

    let beside = |suffix: &str| {
        let mut path = target.as_os_str().to_owned();

        path.push(suffix);
        PathBuf::from(path)
    };

    if !force && beside("-shm").exists() {
        return Ok(Restored::InUse);
    }

    let staged = beside(".restoring");

    fs::copy(dir.join(id).join(DATABASE), &staged)?;
    // On the disk before it takes the name, so a power cut cannot leave half a database under it.
    fs::File::open(&staged)?.sync_all()?;

    // SQLite replays any journal that lies beside a database, so each one stays with the database
    // it belongs to: an earlier restore's goes, and the replaced one's moves before the restored
    // database takes the name.
    // shortcut: a rerun after a kill between moving the journal and the final rename drops that journal; keep a marker file if restores are ever scripted to retry.
    let _ = fs::remove_file(beside(".replaced-wal"));
    // A second name for the replaced database, not a move: the path is never left without one.
    let _ = fs::remove_file(beside(".replaced"));
    if target.exists() {
        // A copy where the filesystem has no hard links.
        fs::hard_link(target, beside(".replaced")).or_else(|_| fs::copy(target, beside(".replaced")).map(drop))?;
    }
    let _ = fs::rename(beside("-wal"), beside(".replaced-wal"));
    let _ = fs::remove_file(beside("-shm"));
    fs::rename(&staged, target)?;

    Ok(Restored::Done)
}
