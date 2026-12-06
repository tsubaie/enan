use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Search is "contains" over each module's `search_text`, which only a trigram index can serve...
    tx.query("CREATE EXTENSION IF NOT EXISTS pg_trgm").statement().await?;

    tx.schema()
        .create("settings", |table| {
            table.uuid("id").primary();
            table.string("key");
            // Whose value this is: `workspace`, or a member's id for one of their own preferences.
            table.string("owner").default("workspace");
            table.jsonb("value");
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.unique(["key", "owner"]);
        })
        .await?;

    tx.schema()
        .create("audit_log", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("actor_id").nullable().references("users").null_on_delete();
            table.string("action");
            table.uuid("subject_id");
            table.text("reason").nullable();
            table.jsonb("details").nullable();
            table.timestamps();

            table.index(["subject_id", "created_at"]);
            table.index(["created_at"]);
        })
        .await?;

    tx.schema()
        .create("workspace_setup", |table| {
            table.uuid("id").primary();
            table.string("token_hash").nullable();
            table.timestamp("completed_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("recovery_tokens", |table| {
            table.uuid("id").primary();
            table.string("token_hash");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("mail_settings", |table| {
            table.uuid("id").primary();
            table.string("host");
            table.integer("port");
            table.string("username").default("");
            table.text("password").nullable();
            table.string("from_address");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("ai_credentials", |table| {
            table.uuid("id").primary();
            table.string("provider").unique();
            table.text("api_key");
            table.timestamps();
        })
        .await
}
