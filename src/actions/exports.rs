use std::io::Write;

use laravel::db::{self, Builder};
use laravel::model::Model;
use laravel::str::Uuid;
use laravel::stream::TryStreamExt;
use serde::Serialize;
use serde_json::json;

use crate::actions::audit;
use crate::models::{
    AuditEntry, Comment, CommentLike, Committee, CommitteeDecision, CommitteeMember, Kpi, KpiReading, KpiTarget, Note,
    Objective, Person, Setting, Task, User,
};

const CHUNK_SIZE: u64 = 500;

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
    db::transaction(async |tx| {
        // In production/local, pin all 14 reads to one REPEATABLE READ snapshot so concurrent writes
        // cannot break cross-table references. Tests already run inside a single refresh_database transaction.
        if laravel::config().app.env != laravel::config::app::Environment::Testing {
            db::query!(tx, "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
                .statement()
                .await?;
        }

        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let mut counts = serde_json::Map::new();

        add_chunked(&mut zip, &mut counts, "users", User::query().order_by(User::id)).await?;
        add_chunked(&mut zip, &mut counts, "people", Person::query().order_by(Person::id)).await?;
        add_chunked(&mut zip, &mut counts, "tasks", Task::query().order_by(Task::id)).await?;
        add_chunked(&mut zip, &mut counts, "notes", Note::query().order_by(Note::id)).await?;
        add(
            &mut zip,
            &mut counts,
            "note_person",
            db::query!("SELECT note_id, person_id FROM note_person")
                .select_as::<NotePerson>()
                .await?,
        )?;
        add_chunked(
            &mut zip,
            &mut counts,
            "comments",
            Comment::query().order_by(Comment::id),
        )
        .await?;
        add_chunked(
            &mut zip,
            &mut counts,
            "comment_likes",
            CommentLike::query().order_by(CommentLike::id),
        )
        .await?;
        add_chunked(
            &mut zip,
            &mut counts,
            "committees",
            Committee::query().order_by(Committee::id),
        )
        .await?;
        add_chunked(
            &mut zip,
            &mut counts,
            "committee_members",
            CommitteeMember::query().order_by(CommitteeMember::id),
        )
        .await?;
        add_chunked(
            &mut zip,
            &mut counts,
            "committee_decisions",
            CommitteeDecision::query().order_by(CommitteeDecision::id),
        )
        .await?;
        add_chunked(
            &mut zip,
            &mut counts,
            "objectives",
            Objective::query().order_by(Objective::id),
        )
        .await?;
        add_chunked(&mut zip, &mut counts, "kpis", Kpi::query().order_by(Kpi::id)).await?;
        add_chunked(
            &mut zip,
            &mut counts,
            "kpi_readings",
            KpiReading::query().order_by(KpiReading::id),
        )
        .await?;
        add_chunked(
            &mut zip,
            &mut counts,
            "kpi_targets",
            KpiTarget::query().order_by(KpiTarget::id),
        )
        .await?;
        add_chunked(
            &mut zip,
            &mut counts,
            "audit_log",
            AuditEntry::query().order_by(AuditEntry::id),
        )
        .await?;
        // The workspace's settings and each member's own preferences: `owner` says whose.
        add_chunked(
            &mut zip,
            &mut counts,
            "settings",
            Setting::query().order_by(Setting::id),
        )
        .await?;

        let manifest = json!({ "created_at": laravel::now(), "tables": counts });

        file(&mut zip, "manifest.json", &manifest)?;

        let bytes = zip.finish().map_err(std::io::Error::other)?.into_inner();

        Ok(bytes)
    })
    .await
}

/// Who a note names: the join table has no model of its own.
#[derive(Serialize, db::FromRow)]
struct NotePerson {
    note_id: Uuid,
    person_id: Uuid,
}

type Zip = zip::ZipWriter<std::io::Cursor<Vec<u8>>>;

async fn add_chunked<M>(
    zip: &mut Zip,
    counts: &mut serde_json::Map<String, serde_json::Value>,
    table: &str,
    query: Builder<M>,
) -> laravel::Result<()>
where
    M: Model + Serialize + Send + 'static,
{
    zip.start_file(format!("{table}.json"), zip::write::SimpleFileOptions::default())
        .map_err(std::io::Error::other)?;
    zip.write_all(b"[")?;

    let mut total: usize = 0;
    let mut pages = query.chunk(CHUNK_SIZE);

    while let Some(rows) = pages.try_next().await? {
        for row in rows {
            if total > 0 {
                zip.write_all(b",\n")?;
            } else {
                zip.write_all(b"\n")?;
            }
            zip.write_all(&serde_json::to_vec_pretty(&row)?)?;
            total += 1;
        }
    }

    if total > 0 {
        zip.write_all(b"\n")?;
    }
    zip.write_all(b"]")?;
    counts.insert(table.to_owned(), json!(total));

    Ok(())
}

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
