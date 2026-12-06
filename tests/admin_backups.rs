use std::fs;
use std::path::PathBuf;

use app::actions::backups::{self, Restored};
use app::http::handlers::{backup_downloads, backups as handler, exports, sessions};
use app::jobs::CreateBackup;
use app::models::{AuditEntry, User};
use laravel::config::database::ConnectionConfig;
use laravel::db::{self, DatabaseManager};
use laravel::queue;
use laravel::testing::prelude::*;

/// A folder of this test's own, under the system's temporary directory: never the application's storage.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("enan-rust-test-{}-{name}", std::process::id()));

    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("a temporary folder");

    dir
}

/// A backup made of a stand-in database file, sealed as a real one is.
fn fake_backup(dir: &std::path::Path, content: &str) -> String {
    let id = laravel::str::uuid7().to_string();
    let folder = dir.join(&id);

    fs::create_dir_all(&folder).expect("the folder");
    fs::write(folder.join("db.sqlite"), content).expect("the file");
    backups::seal(&folder, &id).expect("the manifest");

    id
}

#[laravel::test]
async fn admin_b12_backups_and_export_are_an_administrators(app: Application) -> laravel::Result<()> {
    let member = User::factory().create().await?;
    let queue = queue::fake();
    let id = laravel::str::uuid7();

    app.get(route!(handler::index)?)
        .await
        .assert_redirect_to(route!(sessions::create)?);
    app.get(route!(handler::index)?)
        .acting_as(&member)
        .await
        .assert_status(403);
    app.post(route!(handler::store)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);
    app.delete(route!(handler::destroy, id)?)
        .from("/")
        .acting_as(&member)
        .await
        .assert_status(403);
    app.get(route!(backup_downloads::show, id)?)
        .acting_as(&member)
        .await
        .assert_status(403);
    app.get(route!(exports::show)?)
        .acting_as(&member)
        .await
        .assert_status(403);

    queue.assert_nothing_pushed();

    Ok(())
}

#[laravel::test]
async fn admin_b12_create_backup_queues_the_job(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let queue = queue::fake();

    app.get(route!(handler::index)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_inertia()
        .component("admin/Backups");
    app.post(route!(handler::store)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();

    queue.assert_pushed_where::<CreateBackup>(|job| job.requested_by == Some(admin.id));

    Ok(())
}

#[laravel::test]
async fn admin_b12_only_a_folder_whose_manifest_and_sizes_agree_is_a_backup(_app: Application) -> laravel::Result<()> {
    let dir = scratch("list");
    let good = fake_backup(&dir, "one");
    let tampered = fake_backup(&dir, "two");

    fs::write(dir.join(&tampered).join("db.sqlite"), "longer than it was")?;
    fs::create_dir_all(dir.join("not-a-backup"))?;

    let listed = backups::rows(&dir);

    assert_eq!(listed.len(), 1);
    assert_eq!((listed[0].id.as_str(), listed[0].bytes), (good.as_str(), 3));
    // An id that is not a UUID never reaches the disk, so it cannot name another folder.
    assert!(backups::read(&dir, "../list").is_none());

    Ok(())
}

#[laravel::test]
async fn admin_b12_retention_keeps_the_newest_and_zero_keeps_all(app: Application) -> laravel::Result<()> {
    let dir = scratch("prune");
    let mut ids = Vec::new();

    for content in ["a", "b", "c"] {
        ids.push(fake_backup(&dir, content));
        app.travel(1.minutes());
    }
    fs::create_dir_all(dir.join("keep-me"))?;

    assert_eq!(backups::prune(&dir, 0), 0);
    assert_eq!(backups::prune(&dir, 2), 1);

    let kept: Vec<String> = backups::list(&dir).into_iter().map(|backup| backup.id).collect();

    assert_eq!(kept, vec![ids[2].clone(), ids[1].clone()]);
    // A folder that is not a backup is never deleted.
    assert!(dir.join("keep-me").exists());

    Ok(())
}

#[laravel::test]
async fn admin_b44_a_download_needs_the_checksums_to_agree_and_is_audited(_app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let dir = scratch("download");
    let id = fake_backup(&dir, "same size");

    let bytes = backups::archive(&admin, &dir, &id).await?.expect("the archive");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a zip");
    let names: Vec<String> = (0..zip.len())
        .map(|index| zip.by_index(index).expect("an entry").name().to_owned())
        .collect();

    assert_eq!(names, ["db.sqlite", "manifest.json"]);
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("backup.downloaded"))
            .count()
            .await?,
        1
    );

    // The same size with other content: the list still shows it, a download refuses it.
    fs::write(dir.join(&id).join("db.sqlite"), "SAME SIZE")?;
    assert_eq!(backups::rows(&dir).len(), 1);
    assert!(backups::archive(&admin, &dir, &id).await?.is_none());

    Ok(())
}

#[laravel::test]
async fn admin_b12_deleting_removes_the_folder_and_a_stranger_folder_is_not_found(
    app: Application,
) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let dir = scratch("delete");
    let id = fake_backup(&dir, "x");

    assert!(backups::delete(&admin, &dir, &id).await?);
    assert!(!dir.join(&id).exists());
    assert!(!backups::delete(&admin, &dir, &id).await?);

    app.delete(route!(handler::destroy, laravel::str::uuid7())?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.get(route!(backup_downloads::show, laravel::str::uuid7())?)
        .acting_as(&admin)
        .await
        .assert_not_found();

    Ok(())
}

#[ignore = "SQLite file backup; rebuilt on pg_dump and pg_restore"]
#[laravel::test]
async fn admin_b13_restore_replaces_a_database_file_only_from_a_verified_backup(
    _app: Application,
) -> laravel::Result<()> {
    let dir = scratch("restore");
    let target = scratch("restore-target").join("database.sqlite");
    let id = fake_backup(&dir, "the backed up database");

    fs::write(&target, "the live database")?;
    fs::write(target.with_extension("sqlite-wal"), "an old journal")?;

    assert_eq!(backups::restore(&dir, &id, &target, false)?, Restored::Done);
    assert_eq!(fs::read_to_string(&target)?, "the backed up database");
    assert!(!target.with_extension("sqlite-wal").exists());
    // The database that was replaced is kept beside the restored one, with its journal.
    assert_eq!(
        fs::read_to_string(target.with_extension("sqlite.replaced"))?,
        "the live database"
    );
    assert_eq!(
        fs::read_to_string(target.with_extension("sqlite.replaced-wal"))?,
        "an old journal"
    );

    // The next restore replaces a database with no journal: the earlier one's is not left beside
    // the copy kept of it, where SQLite would replay it.
    assert_eq!(backups::restore(&dir, &id, &target, false)?, Restored::Done);
    assert!(target.with_extension("sqlite.replaced").exists());
    assert!(!target.with_extension("sqlite.replaced-wal").exists());

    // ADMIN-B32: a backup whose content no longer matches its checksum changes nothing.
    fs::write(dir.join(&id).join("db.sqlite"), "THE BACKED UP DATABASE")?;
    fs::write(&target, "the live database")?;
    assert_eq!(backups::restore(&dir, &id, &target, false)?, Restored::NotABackup);
    assert_eq!(fs::read_to_string(&target)?, "the live database");

    Ok(())
}

#[ignore = "SQLite file backup; rebuilt on pg_dump and pg_restore"]
#[laravel::test]
async fn admin_b13_restore_refuses_a_database_that_is_open_unless_forced(_app: Application) -> laravel::Result<()> {
    let dir = scratch("restore-open");
    let target = scratch("restore-open-target").join("database.sqlite");
    let id = fake_backup(&dir, "the backed up database");

    fs::write(&target, "the live database")?;
    // SQLite keeps this file while any connection is open.
    fs::write(target.with_extension("sqlite-shm"), "shared memory")?;

    assert_eq!(backups::restore(&dir, &id, &target, false)?, Restored::InUse);
    assert_eq!(fs::read_to_string(&target)?, "the live database");
    assert!(!target.with_extension("sqlite.replaced").exists());

    assert_eq!(backups::restore(&dir, &id, &target, true)?, Restored::Done);
    assert_eq!(fs::read_to_string(&target)?, "the backed up database");
    assert!(!target.with_extension("sqlite-shm").exists());

    Ok(())
}

// The test's own database is inside a transaction, where SQLite refuses VACUUM, so the snapshot is
// taken of a database file of the test's own.
#[ignore = "SQLite file backup; rebuilt on pg_dump and pg_restore"]
#[laravel::test]
async fn admin_b33_the_snapshot_is_a_database_that_opens_with_the_rows(app: Application) -> laravel::Result<()> {
    let dir = scratch("snapshot");
    let database = app.resolve::<DatabaseManager>().await;
    let open = |file: &str| {
        database.connect(ConnectionConfig::new(format!(
            "sqlite://{}?mode=rwc",
            dir.join(file).display()
        )))
    };
    let source = open("source.sqlite")?;

    db::query!(source.clone(), "CREATE TABLE things (name TEXT)")
        .statement()
        .await?;
    db::query!(source.clone(), "INSERT INTO things (name) VALUES ('kept')")
        .insert()
        .await?;

    backups::snapshot(source, &dir.join("db.sqlite")).await?;

    let backup = backups::seal(&dir, "snapshot")?;
    let names = db::query!(open("db.sqlite")?, "SELECT name FROM things")
        .select_as::<String>()
        .await?;

    assert_eq!(names, ["kept"]);
    assert!(backup.files["db.sqlite"].bytes > 0);

    Ok(())
}

#[laravel::test]
async fn admin_b12_a_staging_folder_left_by_a_stopped_backup_is_cleared_after_an_hour(
    _app: Application,
) -> laravel::Result<()> {
    let dir = scratch("staging");
    let (old, fresh, other) = (dir.join(".staging-old"), dir.join(".staging-fresh"), dir.join("other"));

    for folder in [&old, &fresh, &other] {
        fs::create_dir_all(folder)?;
    }
    for folder in [&old, &other] {
        fs::File::open(folder)?
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 3600))?;
    }

    backups::clear_abandoned(&dir);

    assert!(!old.exists());
    // One still being written stays, and so does a folder that is not a staging folder.
    assert!(fresh.exists() && other.exists());

    Ok(())
}

#[laravel::test]
async fn admin_b14_the_export_holds_each_table_and_no_secret(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;

    app.get(route!(exports::show)?)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_download(&format!("enan-export-{}.zip", laravel::now().format("%Y-%m-%d")));

    app::actions::settings::set_preference(&admin, "user.theme", Some(&serde_json::json!("dark")))
        .await?
        .expect("saved");

    let bytes = app::actions::exports::build(&admin).await?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a zip");
    let users = std::io::read_to_string(zip.by_name("users.json").expect("the users"))?;

    assert!(users.contains(&admin.email));
    assert!(!users.contains("\"password\"") && !users.contains("$2"));
    for file in [
        "manifest.json",
        "people.json",
        "tasks.json",
        "notes.json",
        "note_person.json",
        "comments.json",
        "comment_likes.json",
        "committees.json",
        "objectives.json",
        "kpis.json",
        "kpi_readings.json",
        "kpi_targets.json",
        "audit_log.json",
        "settings.json",
    ] {
        assert!(zip.by_name(file).is_ok(), "{file} is in the export");
    }
    // A member's own preferences are exported beside the workspace's settings.
    assert!(std::io::read_to_string(zip.by_name("settings.json").expect("the settings"))?.contains("user.theme"));
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("export.downloaded"))
            .count()
            .await?,
        2
    );

    Ok(())
}
