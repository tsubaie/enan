use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("assistant_proposals", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("user_id").references("users").cascade_on_delete();
            table
                .foreign_uuid("thread_id")
                .references("assistant_threads")
                .cascade_on_delete();
            table
                .foreign_uuid("turn_id")
                .references("assistant_turns")
                .cascade_on_delete();
            table.string("kind");
            table.string("status").default("pending");
            table.integer("position").default(0);
            table.string("target_entity_type").nullable();
            table.uuid("target_entity_id").nullable();
            table.big_integer("expected_revision").nullable();
            table.jsonb("before_snapshot").default("{}");
            table.jsonb("payload").default("{}");
            table.jsonb("warnings").default("[]");
            table.string("result_entity_type").nullable();
            table.uuid("result_entity_id").nullable();
            table.jsonb("undo_data").default("{}");
            table.string("error_code").nullable();
            table.timestamp("applied_at").nullable();
            table.timestamp("undone_at").nullable();
            table.timestamp("discarded_at").nullable();
            table.timestamps();

            table.index(["turn_id", "position"]);
            table.index(["thread_id", "created_at"]);
            table.index(["user_id", "status"]);
        })
        .await
}
