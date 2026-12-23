use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_proposals", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("run_id").references("ai_runs").cascade_on_delete();
            table.foreign_uuid("owner_id").references("users").cascade_on_delete();
            table.string("source_type");
            table.uuid("source_id");
            table.big_integer("source_revision").nullable();
            table.integer("generation").default(1);
            table.string("kind");
            table.string("status");
            table.integer("position").default(0);
            table
                .foreign_uuid("depends_on_id")
                .nullable()
                .references("ai_proposals")
                .null_on_delete();
            table.jsonb("payload");
            table.text("source_quote").nullable();
            table.jsonb("warnings").default("[]");
            table.string("result_entity_type").nullable();
            table.uuid("result_entity_id").nullable();
            table.timestamp("expires_at").nullable();
            table.timestamp("committed_at").nullable();
            table.timestamps();

            table.index(["owner_id", "source_type", "source_id", "status"]);
            table.index(["run_id", "position"]);
            table.index(["expires_at"]);
        })
        .await
}
