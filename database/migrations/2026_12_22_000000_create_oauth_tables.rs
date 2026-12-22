use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("oauth_clients", |table| {
            table.uuid("id").primary();
            table.string("name");
            table.jsonb("redirect_uris");
            table.timestamp("last_used_at");
            table.timestamps();

            table.index(["last_used_at"]);
        })
        .await?;

    tx.schema()
        .create("oauth_grants", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("user_id").references("users").cascade_on_delete();
            table
                .foreign_uuid("client_id")
                .references("oauth_clients")
                .cascade_on_delete();
            table.jsonb("scopes");
            table.text("redirect_uri");
            table.string("code_challenge");
            table.timestamp("expires_at");
            table.timestamp("last_used_at").nullable();
            table.timestamp("revoked_at").nullable();
            table.timestamps();

            table.index(["user_id"]);
            table.index(["client_id"]);
        })
        .await?;

    tx.schema()
        .create("oauth_tokens", |table| {
            table.uuid("id").primary();
            table
                .foreign_uuid("grant_id")
                .references("oauth_grants")
                .cascade_on_delete();
            table.string("kind");
            table.string("digest").unique();
            table.timestamp("expires_at");
            table.timestamp("used_at").nullable();
            table.timestamps();

            table.index(["grant_id"]);
            table.index(["expires_at"]);
            table.check("oauth_tokens_kind_check", col("kind").is_in(["code", "access", "refresh"]));
        })
        .await
}
