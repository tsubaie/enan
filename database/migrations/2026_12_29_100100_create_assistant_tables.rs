use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("assistant_threads", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("user_id").references("users").cascade_on_delete();
            table.string("conversation_id").nullable().unique();
            table.string("title").default("");
            table.string("context_entity_type").nullable();
            table.uuid("context_entity_id").nullable();
            table.timestamp("archived_at").nullable();
            table.timestamp("last_activity_at");
            table.timestamps();

            table.index(["user_id", "archived_at", "last_activity_at"]);
            table.index(["user_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("assistant_turns", |table| {
            table.uuid("id").primary();
            table
                .foreign_uuid("thread_id")
                .references("assistant_threads")
                .cascade_on_delete();
            table.string("role");
            table.text("content").default("");
            table.string("status").default("completed");
            table.jsonb("tool_activity").default("[]");
            table.jsonb("citations").default("[]");
            table.jsonb("meta").default("{}");
            table.timestamps();

            table.index(["thread_id", "created_at"]);
        })
        .await
}
