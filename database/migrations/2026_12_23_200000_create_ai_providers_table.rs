use laravel::db::{self, Transaction};

/// AI-B02: a key and its endpoint belong to a provider, not to each place a model is chosen.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_providers", |table| {
            table.uuid("id").primary();
            table.string("provider").unique();
            table.string("base_url").nullable();
            table.text("api_key").nullable();
            table.boolean("is_local").default(false);
            table.timestamp("verified_at").nullable();
            table.timestamps();
        })
        .await?;

    // One per provider: a slot with a key wins, then the latest.
    db::query!(
        tx,
        "INSERT INTO ai_providers (id, provider, base_url, api_key, is_local, verified_at, created_at, updated_at)
         SELECT DISTINCT ON (provider) id, provider, base_url, api_key, is_local, last_tested_at, created_at, updated_at
         FROM ai_settings ORDER BY provider, (api_key IS NULL), updated_at DESC"
    )
    .statement()
    .await?;

    tx.schema()
        .alter("ai_settings", |table| {
            table.drop_column("base_url");
            table.drop_column("api_key");
        })
        .await
}
