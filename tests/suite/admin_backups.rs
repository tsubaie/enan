use std::fs;
use std::path::Path;

use app::actions::backups;
use app::config::filesystems::BACKUPS_DISK;
use app::http::handlers::{backup_downloads, backups as handler, exports, sessions};
use app::jobs::CreateBackup;
use app::models::{AuditEntry, User};
use laravel::process;
use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;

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
        .assert_redirect_back_without_errors()
        .assert_session_has("inertia.flash_data.status", "backup-started");

    queue.assert_pushed::<CreateBackup>();

    Ok(())
}

#[laravel::test]
async fn admin_b12_a_waiting_nightly_backup_does_not_refuse_create_backup(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let queue = queue::fake();
    laravel::queue::dispatch(CreateBackup { requested_by: None }).await?;

    app.post(route!(handler::store)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();

    queue.assert_pushed_times::<CreateBackup>(2);
    assert!(backups::in_progress().await?);

    Ok(())
}

#[laravel::test]
async fn admin_b12_a_refused_dispatch_leaves_no_backup_in_progress(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let queue = queue::fake();
    // A manual job still holds its lock after its claim has lapsed.
    laravel::queue::dispatch(CreateBackup {
        requested_by: Some(admin.id),
    })
    .await?;

    app.post(route!(handler::store)?)
        .from("/")
        .acting_as(&admin)
        .await
        .assert_redirect_back_without_errors();

    queue.assert_pushed_times::<CreateBackup>(1);
    assert!(!backups::in_progress().await?);

    Ok(())
}

#[laravel::test]
async fn admin_b12_a_backup_in_progress_is_not_started_twice(app: Application) -> laravel::Result<()> {
    let admin = User::factory().admin().create().await?;
    let queue = queue::fake();
    let create = async || {
        app.post(route!(handler::store)?)
            .from("/")
            .acting_as(&admin)
            .await
            .assert_redirect_back_without_errors();

        Ok::<_, laravel::Error>(())
    };
    let in_progress = async |expected: bool| {
        app.get(route!(handler::index)?)
            .acting_as(&admin)
            .await
            .assert_inertia()
            .equals("in_progress", expected);

        Ok::<_, laravel::Error>(())
    };

    in_progress(false).await?;
    create().await?;
    create().await?;
    queue.assert_pushed_times::<CreateBackup>(1);
    in_progress(true).await?;

    // The queued run clears the flag even when it fails: here `pg_dump` is missing and so is docker.
    let _processes = process::fake().with("*", process::result().failed_to_start(std::io::ErrorKind::NotFound));
    app.job(CreateBackup {
        requested_by: Some(admin.id),
    })
    .await
    .assert_failed();
    in_progress(false).await?;

    Ok(())
}

#[laravel::test]
async fn admin_b12_the_nightly_backup_stands_aside_while_another_is_in_progress(
    app: Application,
) -> laravel::Result<()> {
    assert!(backups::claim().await?, "a backup asked for from the page");
    let processes = process::fake();

    app.job(CreateBackup { requested_by: None }).await.assert_succeeded();

    processes.assert_nothing_ran();
    assert!(backups::in_progress().await?, "the other backup still holds its claim");
    assert_eq!(
        AuditEntry::query()
            .filter(AuditEntry::action.eq("backup.created"))
            .count()
            .await?,
        0
    );

    Ok(())
}

#[laravel::test]
async fn admin_b12_backup_create_refuses_while_a_backup_is_in_progress(app: Application) -> laravel::Result<()> {
    assert!(backups::claim().await?, "a backup asked for from the page");
    let processes = process::fake();

    app.command("backup:create")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("already in progress");

    processes.assert_nothing_ran();
    assert!(backups::in_progress().await?, "the other backup still holds its claim");

    Ok(())
}

#[laravel::test]
async fn admin_b12_only_a_folder_whose_manifest_and_sizes_agree_is_a_backup(_app: Application) -> laravel::Result<()> {
    let _disk = storage::fake(BACKUPS_DISK)?;
    let dir = backups::dir()?;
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
    let _disk = storage::fake(BACKUPS_DISK)?;
    let dir = backups::dir()?;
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
    let _disk = storage::fake(BACKUPS_DISK)?;
    let dir = backups::dir()?;
    let id = fake_backup(&dir, "same size");

    let bytes = backups::archive(&admin, &dir, &id).await?.expect("the archive");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("a zip");
    let names: Vec<String> = (0..zip.len())
        .map(|index| {
            zip.by_index(index)
                .expect("an entry")
                .name()
                .expect("a name")
                .into_owned()
        })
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
    let _disk = storage::fake(BACKUPS_DISK)?;
    let dir = backups::dir()?;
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

#[laravel::test]
async fn admin_b12_admin_b78_what_a_stopped_backup_or_restore_left_is_cleared_after_an_hour(
    _app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake(BACKUPS_DISK)?;
    let dir = backups::dir()?;
    let (old, fresh, other) = (dir.join(".staging-old"), dir.join(".staging-fresh"), dir.join("other"));

    for folder in [&old, &fresh, &other] {
        fs::create_dir_all(folder)?;
    }
    let script = dir.join(".staging-restore.sql");
    fs::write(&script, "-- the whole database")?;
    let abandoned = fs::metadata(&fresh)?.modified()? - std::time::Duration::from_secs(2 * 3600);
    for left in [&old, &other, &script] {
        fs::File::open(left)?.set_modified(abandoned)?;
    }

    backups::clear_abandoned(&dir);

    assert!(!old.exists() && !script.exists());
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

#[laravel::test]
async fn admin_b12_create_backup_job_writes_and_audits_manual_and_scheduled_runs(
    app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake(BACKUPS_DISK)?;
    let dir = backups::dir()?;
    let admin = User::factory().admin().create().await?;
    let processes = process::fake()
        .with(
            "pg_dump *",
            process::result().failed_to_start(std::io::ErrorKind::NotFound),
        )
        .with("docker compose exec *", "fake-pg-dump-bytes");

    app.job(CreateBackup {
        requested_by: Some(admin.id),
    })
    .await
    .assert_succeeded();
    app.job(CreateBackup { requested_by: None }).await.assert_succeeded();

    processes.assert_ran_where(|process| process.program() == "docker");
    assert_eq!(backups::rows(&dir).len(), 2);

    let entries = AuditEntry::query()
        .filter(AuditEntry::action.eq("backup.created"))
        .order_by(AuditEntry::id)
        .get()
        .await?;

    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].actor_id, Some(admin.id));
    assert_eq!(entries[0].details.as_ref().expect("details")["trigger"], "manual");
    assert_eq!(entries[0].details.as_ref().expect("details")["bytes"], 18);
    assert_eq!(entries[1].actor_id, None);
    assert_eq!(entries[1].details.as_ref().expect("details")["trigger"], "scheduled");
    assert_eq!(entries[1].details.as_ref().expect("details")["bytes"], 18);

    Ok(())
}

#[laravel::test]
async fn admin_b33_pg_dump_passes_credentials_via_env_and_never_in_argv(_app: Application) -> laravel::Result<()> {
    let _disk = storage::fake(BACKUPS_DISK)?;
    let fake = laravel::process::fake().with(
        "pg_dump *",
        laravel::process::result()
            .exit_code(1)
            .error_output("pg_dump: connection failed"),
    );
    let target = backups::dir()?.join("test.dump");

    let outcome = backups::snapshot_database(&target).await;
    assert!(outcome.is_err());

    fake.assert_ran_where(|invocation| {
        invocation.program() == "pg_dump"
            && invocation
                .arguments()
                .iter()
                .all(|arg| !arg.to_string_lossy().contains("postgres://"))
            && invocation.env("PGDATABASE").is_some()
    });

    Ok(())
}

/// A backup whose manifest agrees with its database file.
fn stored_backup(dir: &Path) -> laravel::Result<String> {
    let id = laravel::str::uuid7().to_string();
    let folder = dir.join(&id);
    fs::create_dir_all(&folder)?;
    let dump = folder.join("database.dump");
    fs::write(&dump, b"PGDMP-fake")?;
    let manifest = json!({
        "id": id,
        "created_at": laravel::now().timestamp(),
        "files": { "database.dump": { "bytes": 10, "sha256": app::support::digest::sha256_file(&dump)? } },
    });
    fs::write(folder.join("manifest.json"), serde_json::to_vec(&manifest)?)?;

    Ok(id)
}

#[laravel::test]
async fn admin_b78_mcp_b14_mobile_b11_a_restore_is_one_transaction_and_ends_connections(
    _app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake(BACKUPS_DISK)?;
    let dir = backups::dir()?;
    let id = stored_backup(&dir)?;

    let fake = laravel::process::fake().with("*", laravel::process::result());
    laravel::cache::put("settings:workspace", "from before the restore", 1.hour()).await?;
    backups::restore_database(&dir, &id).await?;

    assert!(!laravel::cache::has("settings:workspace").await?);

    for tool in ["pg_restore", "psql"] {
        fake.assert_ran_where(|invocation| {
            invocation.program() == tool
                && invocation
                    .arguments()
                    .iter()
                    .all(|arg| !arg.to_string_lossy().contains("postgres://"))
                && invocation.env("PGDATABASE").is_some()
        });
    }
    // ADMIN-B78: the data goes and comes in one transaction, and the newer tables are then added.
    // MCP-B14 & VOICE-B07: restored connections end and pending AI runs cancel in that same transaction.
    fake.assert_ran_where(|invocation| {
        let arguments = invocation.arguments();
        let at = |wanted: &str| arguments.iter().position(|arg| arg.to_string_lossy().contains(wanted));

        invocation.program() == "psql"
            && at("--single-transaction").is_some()
            && at("--file").is_some_and(|script| {
                at("SET revoked_at").is_some_and(|ended| ended > script)
                    && at("error_code = 'restored'").is_some_and(|cancelled| cancelled > script)
            })
    });
    fake.assert_ran_where(|invocation| invocation.arguments().iter().any(|arg| arg == "migrate"));
    assert_eq!(fs::read_dir(&dir)?.count(), 1);

    // Execute the exact restore cleanup SQL against real PostgreSQL to prove it cancels `reserved`
    // AI runs, releases their `reserved_micros`, and preserves `uncertain` holds.
    let admin = User::factory().admin().create().await?;
    let pending = app::ai::budget::reserve(app::ai::budget::ReservationRequest {
        actor_id: Some(admin.id),
        capability: "note_improve".to_owned(),
        source_type: Some("note".to_owned()),
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: "openrouter".to_owned(),
        model: "anthropic/claude-sonnet-4.6".to_owned(),
        destination_kind: "external".to_owned(),
        destination_label: "openrouter.ai".to_owned(),
        max_cost_micros: Some(400_000),
    })
    .await?
    .expect("pending reservation");
    let uncertain = app::ai::budget::reserve(app::ai::budget::ReservationRequest {
        actor_id: Some(admin.id),
        capability: "note_improve".to_owned(),
        source_type: Some("note".to_owned()),
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: "openrouter".to_owned(),
        model: "anthropic/claude-sonnet-4.6".to_owned(),
        destination_kind: "external".to_owned(),
        destination_label: "openrouter.ai".to_owned(),
        max_cost_micros: Some(150_000),
    })
    .await?
    .expect("uncertain reservation");
    app::ai::budget::settle(
        uncertain.run_id,
        app::ai::budget::Settlement::Uncertain {
            held_micros: 150_000,
            attempts: 1,
            error_code: "timeout",
        },
    )
    .await?;

    laravel::db::default_connection()?
        .query(backups::CANCEL_PENDING_AI_RUNS)
        .statement()
        .await?;

    laravel::auth::PersonalAccessToken::create(&admin, "iPhone").await?;
    app::actions::mobile::approve(&admin, "a challenge").await?;
    laravel::db::default_connection()?
        .query(backups::DISCONNECT_EVERYONE)
        .statement()
        .await?;
    assert!(laravel::auth::PersonalAccessToken::of(&admin).await?.is_empty());
    assert_eq!(app::models::AppSignInCode::query().count().await?, 0);

    let pending_after = app::models::AiRun::find_or_fail(pending.run_id).await?;
    assert_eq!(pending_after.status, app::models::AiRun::STATUS_CANCELLED);
    assert_eq!(pending_after.error_code.as_deref(), Some("restored"));
    assert!(pending_after.settled_at.is_some());

    let uncertain_after = app::models::AiRun::find_or_fail(uncertain.run_id).await?;
    assert_eq!(uncertain_after.status, app::models::AiRun::STATUS_UNCERTAIN);

    let summary = app::ai::budget::monthly_summary().await?;
    assert_eq!(summary.reserved_micros, 150_000);

    Ok(())
}

#[laravel::test]
async fn admin_b78_a_restore_that_fails_says_where_and_leaves_no_copy_behind(_app: Application) -> laravel::Result<()> {
    let _disk = storage::fake(BACKUPS_DISK)?;
    let dir = backups::dir()?;
    let id = stored_backup(&dir)?;
    let script = dir.join(format!(".staging-{id}.sql"));

    let unpacked = script.clone();
    let replay_fails = process::fake()
        .with("pg_restore *", move |_: &process::Invocation| {
            fs::write(&unpacked, "-- the whole database").expect("the script is written");
            process::result()
        })
        .with("psql *", process::result().error_output("disk full").exit_code(3));
    let error = backups::restore_database(&dir, &id).await.unwrap_err().to_string();
    assert!(error.contains("psql failed: disk full"), "{error}");
    assert!(!script.exists());
    replay_fails.assert_not_ran("*migrate*");
    drop(replay_fails);

    // The data and the end of its connections are in by then, so only the tables are named.
    let update_fails = process::fake()
        .with(
            "*migrate*",
            process::result().error_output("no such column").exit_code(1),
        )
        .with("*", process::result());
    let error = backups::restore_database(&dir, &id).await.unwrap_err().to_string();
    assert!(
        error.contains("was restored") && error.contains("no such column"),
        "{error}"
    );
    update_fails.assert_ran_where(|invocation| {
        invocation
            .arguments()
            .iter()
            .any(|arg| arg.to_string_lossy().contains("SET revoked_at"))
    });

    Ok(())
}

#[laravel::test]
async fn search_b13_restore_re_enables_pgvector_even_when_migration_row_already_exists(
    _app: Application,
) -> laravel::Result<()> {
    let _disk = storage::fake(BACKUPS_DISK)?;
    let dir = backups::dir()?;
    let id = stored_backup(&dir)?;
    let conn = laravel::db::default_connection()?;

    // Simulate a backup taken on stock PostgreSQL 19 after the migration was already recorded:
    // `vector` is absent while `migrations` keeps its row, so `migrate --force` is a no-op.
    conn.query("DROP EXTENSION IF EXISTS vector CASCADE")
        .statement()
        .await?;
    assert!(!app::support::pgvector::status_on(&conn).await?.enabled);

    let _fake = process::fake().with("*", process::result());
    laravel::cache::put("settings:workspace", "stale", 1.hour()).await?;
    backups::restore_database(&dir, &id).await?;

    assert!(!laravel::cache::has("settings:workspace").await?);
    assert!(app::support::pgvector::status_on(&conn).await?.enabled);
    assert!(app::support::pgvector::embedding_tables_ready_on(&conn).await?);

    Ok(())
}
