use std::io::Write;

use laravel::db;
use laravel::str::Uuid;
use serde::Serialize;
use serde_json::json;

use crate::actions::audit;
use crate::models::{
    AuditEntry, Comment, CommentLike, Committee, Kpi, KpiReading, KpiTarget, Note, Objective, Person, Setting, Task,
    User,
};

/// ADMIN-B14: everything the workspace holds as one zip: a manifest and one JSON file per table.
/// shortcut: each module's table is named here one by one; add a new module's table when it lands.
/// Sessions, queued jobs, sign-in tokens and every secret (passwords, the mail password) are
/// left out: the models never serialize them.
/// shortcut: built in memory and sent at once; make it a queued job with a download when a workspace outgrows that.
pub async fn build(actor: &User) -> laravel::Result<Vec<u8>> {
    let bytes = snapshot_bytes().await?;

    audit::record_change(Some(actor), "export.downloaded", AuditEntry::WORKSPACE, json!({})).await?;

    Ok(bytes)
}

/// Builds a consistent workspace snapshot zip (one JSON file per table + manifest, no secrets).
pub async fn snapshot_bytes() -> laravel::Result<Vec<u8>> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut counts = serde_json::Map::new();

    add(&mut zip, &mut counts, "users", User::query().get().await?)?;
    add(&mut zip, &mut counts, "people", Person::query().get().await?)?;
    add(&mut zip, &mut counts, "tasks", Task::query().get().await?)?;
    add(&mut zip, &mut counts, "notes", Note::query().get().await?)?;
    add(
        &mut zip,
        &mut counts,
        "note_person",
        db::query!("SELECT note_id, person_id FROM note_person")
            .select_as::<NotePerson>()
            .await?,
    )?;
    add(&mut zip, &mut counts, "comments", Comment::query().get().await?)?;
    add(
        &mut zip,
        &mut counts,
        "comment_likes",
        CommentLike::query().get().await?,
    )?;
    add(&mut zip, &mut counts, "committees", Committee::query().get().await?)?;
    add(&mut zip, &mut counts, "objectives", Objective::query().get().await?)?;
    add(&mut zip, &mut counts, "kpis", Kpi::query().get().await?)?;
    add(&mut zip, &mut counts, "kpi_readings", KpiReading::query().get().await?)?;
    add(&mut zip, &mut counts, "kpi_targets", KpiTarget::query().get().await?)?;
    add(&mut zip, &mut counts, "audit_log", AuditEntry::query().get().await?)?;
    // The workspace's settings and each member's own preferences: `owner` says whose.
    add(&mut zip, &mut counts, "settings", Setting::query().get().await?)?;

    let manifest = json!({ "created_at": laravel::now(), "tables": counts });

    file(&mut zip, "manifest.json", &manifest)?;

    let bytes = zip.finish().map_err(std::io::Error::other)?.into_inner();

    Ok(bytes)
}

/// Who a note names: the join table has no model of its own.
#[derive(Serialize, db::FromRow)]
struct NotePerson {
    note_id: Uuid,
    person_id: Uuid,
}

type Zip = zip::ZipWriter<std::io::Cursor<Vec<u8>>>;

fn add(
    zip: &mut Zip,
    counts: &mut serde_json::Map<String, serde_json::Value>,
    table: &str,
    rows: Vec<impl Serialize>,
) -> laravel::Result<()> {
    counts.insert(table.to_owned(), json!(rows.len()));

    file(zip, &format!("{table}.json"), &rows)
}

fn file(zip: &mut Zip, name: &str, content: &impl Serialize) -> laravel::Result<()> {
    zip.start_file(name, zip::write::SimpleFileOptions::default())
        .map_err(std::io::Error::other)?;
    zip.write_all(&serde_json::to_vec_pretty(content)?)?;

    Ok(())
}
