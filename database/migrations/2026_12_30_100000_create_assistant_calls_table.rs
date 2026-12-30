use laravel::db::Transaction;

/// ASST-C07: a voice call from its first ring to its summary, which is the turn it points to.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("assistant_calls", |table| {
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
            table.uuid("ai_run_id");
            table.string("provider_call_id").nullable();
            table.jsonb("lines").default("[]");
            table.jsonb("usage").default("{}");
            table.big_integer("cost_micros").default(0);
            table.big_integer("settled_micros").default(0);
            table.timestamp("seen_at");
            table.timestamp("ended_at").nullable();
            table.timestamps();
        })
        .await?;

    // ASST-C07: one call at a time. The schema builder has no partial index, so this is PostgreSQL's own SQL...
    tx.query("CREATE UNIQUE INDEX assistant_calls_live_unique ON assistant_calls (user_id) WHERE ended_at IS NULL")
        .statement()
        .await
        .map(|_| ())
}
