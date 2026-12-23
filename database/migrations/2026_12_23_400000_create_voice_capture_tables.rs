use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("voice_uploads", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("owner_id").references("users").cascade_on_delete();
            table.string("idempotency_key").nullable();
            table.string("mode").default("auto");
            table.string("target_type").nullable();
            table.uuid("target_id").nullable();
            table.string("declared_mime");
            table.string("filename").nullable();
            table.big_integer("expected_bytes").nullable();
            table.integer("duration_seconds").nullable();
            table.timestamp("captured_at").nullable();
            table.boolean("captured_at_uncertain").default(false);
            table.boolean("diarize").default(false);
            table.jsonb("received_chunks").default("[]");
            table.big_integer("total_bytes").default(0);
            table.string("status").default("open");
            table.uuid("capture_id").nullable();
            table.timestamp("expires_at");
            table.timestamps();

            table.index(["owner_id", "status", "expires_at"]);
            table.index(["owner_id", "idempotency_key"]);
        })
        .await?;

    tx.query(
        "CREATE UNIQUE INDEX voice_uploads_owner_idempotency_active_uidx \
         ON voice_uploads (owner_id, idempotency_key) \
         WHERE idempotency_key IS NOT NULL AND status IN ('open', 'committed')",
    )
    .statement()
    .await?;

    tx.schema()
        .create("voice_captures", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("owner_id").references("users").cascade_on_delete();
            table.uuid("upload_id").nullable().unique();
            table.string("mode").default("auto");
            table.string("target_type").nullable();
            table.uuid("target_id").nullable();
            table.string("status");
            table.integer("attempt_generation").default(1);
            table.uuid("active_run_id").nullable();
            table.string("audio_path").nullable();
            table.string("audio_mime");
            table.big_integer("audio_bytes");
            table.string("audio_sha256");
            table.integer("duration_seconds").default(0);
            table.timestamp("captured_at");
            table.boolean("captured_at_uncertain").default(false);
            table.boolean("diarize").default(false);
            table.string("approved_destination_label").nullable();
            table.boolean("approved_destination_local").default(false);
            table.text("transcript").nullable();
            table.jsonb("transcript_segments").nullable();
            table.string("language_detected").nullable();
            table.string("error_code").nullable();
            table.timestamp("transcribed_at").nullable();
            table.timestamp("dispatched_at").nullable();
            table.timestamp("audio_expires_at").nullable();
            table.timestamp("audio_deleted_at").nullable();
            table.timestamp("transcript_expires_at").nullable();
            table.timestamp("review_completed_at").nullable();
            table.timestamps();

            table.index(["owner_id", "status", "created_at"]);
            table.index(["status", "dispatched_at"]);
            table.index(["audio_expires_at"]);
            table.index(["transcript_expires_at"]);
        })
        .await
}
