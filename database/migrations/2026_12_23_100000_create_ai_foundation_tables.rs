use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_settings", |table| {
            table.uuid("id").primary();
            table.string("slot").unique();
            table.string("provider");
            table.string("model");
            table.string("base_url").nullable();
            table.text("api_key").nullable();
            table.boolean("is_local").default(false);
            table.timestamp("last_tested_at").nullable();
            table.boolean("last_test_ok").nullable();
            table.string("last_test_error").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("ai_budget_months", |table| {
            table.string("month").primary();
            table.big_integer("reserved_micros").default(0);
            table.big_integer("spent_micros").default(0);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("ai_runs", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("actor_id").nullable().references("users").null_on_delete();
            table.string("capability");
            table.string("source_type").nullable();
            table.uuid("source_id").nullable();
            table.big_integer("source_revision").nullable();
            table.integer("generation").default(1);
            table.string("provider");
            table.string("model");
            table.string("destination_kind");
            table.string("destination_label");
            table.string("status");
            table.string("budget_month");
            table.big_integer("reserved_micros").default(0);
            table.big_integer("actual_micros").default(0);
            table.big_integer("uncertain_micros").default(0);
            table.big_integer("input_tokens").default(0);
            table.big_integer("output_tokens").default(0);
            table.integer("audio_seconds").default(0);
            table.integer("attempts").default(0);
            table.string("error_code").nullable();
            table.timestamp("settled_at").nullable();
            table.timestamps();

            table.index(["budget_month", "created_at"]);
            table.index(["status", "settled_at"]);
            table.index(["source_type", "source_id"]);
        })
        .await
}
