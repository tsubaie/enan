use std::fs;

use laravel::console::{Console, command};
use laravel::schedule::{self, Schedule};

use crate::actions::{backups, embeddings, reminders};
use crate::http::api_document;
use crate::jobs::{
    CreateBackup, EndAbandonedCalls, PurgeConnections, PurgeNotifications, PurgeTrash, PurgeVoiceData,
    ReconcileEmbeddings, ReconcileVoiceCaptures, SendKpiReminders, SendTaskReminders, SettleAbandonedAiRuns,
    WarnRetiringModels,
};
use crate::services::updater::Updater;

// Times are UTC, as the framework's schedule is.
#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    // ADMIN-B12: nightly workspace backup at 03:00 UTC.
    schedule.job(CreateBackup { requested_by: None }).daily_at("03:00");
    // ADMIN-B48: the trash purge, nightly at 03:30 UTC.
    schedule.job(PurgeTrash).daily_at("03:30");
    // NOTIF-B13: old notification lines, nightly at 03:15 UTC.
    schedule.job(PurgeNotifications).daily_at("03:15");
    // MCP-B09, MOBILE-B14: ended connections, unused apps and phones, nightly at 03:45 UTC.
    schedule.job(PurgeConnections).daily_at("03:45");
    // AI-B12: selected models that are about to retire, daily at 04:00 UTC.
    schedule.job(WarnRetiringModels).daily_at("04:00");
    // VOICE-B05, VOICE-B06, VOICE-B07: expire private uploads, audio, transcripts & proposals even while AI is off.
    schedule.job(PurgeVoiceData).daily_at("04:15");
    // VOICE-B03: recover committed captures whose transcription dispatch was lost before enqueue.
    schedule.job(ReconcileVoiceCaptures).every_five_minutes();
    // AI-B04: spending that a crash left on hold.
    schedule.job(SettleAbandonedAiRuns).hourly();
    // ASST-C10: voice calls whose browser went away.
    schedule.job(EndAbandonedCalls).every_minute();
    // AI-B15: purge trashed embeddings and catch missed dirty events or linked-field renames.
    schedule.job(ReconcileEmbeddings).every_fifteen_minutes();
    // NOTIF-B18, KPIS-B30: reminders go out in the workspace's morning, so each hour asks whether it is.
    schedule.job(SendTaskReminders).hourly().when(reminders::is_due);
    schedule.job(SendKpiReminders).hourly().when(reminders::is_due);
}

/// Announce and install new images of the app (ADMIN-B56). Run by the `updater` service, which
/// alone is given the Docker socket.
#[command("updater:run")]
pub async fn run_updater(console: &mut Console) -> laravel::Result<u8> {
    console.info("Watching the app's channel for new images.");

    Updater::from_config().run().await?;

    Ok(0)
}

/// Write the OpenAPI document of `/api/v1` after a change to what the phone sends or gets (MOBILE-B21).
#[command("api:document")]
pub async fn write_api_document(console: &mut Console) -> laravel::Result<()> {
    let document = serde_json::to_string_pretty(&api_document::document())?;
    fs::write(api_document::PATH, document + "\n")?;
    console.info(format!("Wrote {}.", api_document::PATH));

    Ok(())
}

/// Write a backup now, as the nightly schedule does, and print its ID as JSON.
#[command("backup:create")]
pub async fn create_backup(console: &mut Console) -> laravel::Result<u8> {
    // ADMIN-B12: never alongside a backup that is already queued or running.
    if !backups::claim().await? {
        console.error("A backup is already in progress.");
        return Ok(1);
    }

    if let Err(error) = (CreateBackup { requested_by: None }).run().await {
        console.error(error.to_string());
        return Ok(1);
    }

    // The job audits the backup but does not say which one it wrote: the newest is it.
    match backups::list(&backups::dir()?).first() {
        Some(backup) => {
            console.line(serde_json::json!({ "id": backup.id }).to_string());
            Ok(0)
        }
        None => Ok(1),
    }
}

/// Restore a verified PostgreSQL backup by ID using `pg_restore`.
#[command("backup:restore")]
pub async fn restore_backup(
    /// The backup UUID to restore.
    id: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    match backups::restore_database(&backups::dir()?, &id).await {
        Ok(()) => {
            console.info(format!("Restored backup {id}."));
            Ok(0)
        }
        Err(error) => {
            console.error(error.to_string());
            Ok(1)
        }
    }
}

/// Backfill semantic search embeddings across all eligible workspace modules (#187).
#[command("embeddings:backfill", isolated)]
pub async fn backfill_embeddings(console: &mut Console) -> laravel::Result<u8> {
    let report = embeddings::backfill_all_sync().await?;
    console.info(format!(
        "Indexed {} record(s) across {} batch(es) ({} stale skipped).",
        report.records_written, report.batches_run, report.records_discarded_stale
    ));

    if let Some(reason) = report.stopped_reason {
        console.warn(format!("Stopped early: {reason}"));
        return Ok(1);
    }

    Ok(0)
}
