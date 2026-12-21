use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("oauth_clients", |table| {
            table.uuid("id").primary();
            table.string("client_id").unique();
            table.string("client_name");
            table.string("client_type");
            table.jsonb("redirect_uris");
            table.jsonb("grant_types");
            table.jsonb("response_types");
            table.string("token_endpoint_auth_method").default("none");
            table.text("requested_scope").nullable();
            table.timestamp("last_used_at").nullable();
            table.timestamp("disabled_at").nullable();
            table.timestamps();

            table.index(["created_at"]);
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
            table.string("resource");
            table.jsonb("scopes");
            table.jsonb("selected_domains");
            table.timestamp("consented_at");
            table.timestamp("expires_at");
            table.timestamp("last_used_at").nullable();
            table.timestamp("revoked_at").nullable();
            table.timestamps();

            table.index(["user_id", "revoked_at"]);
            table.index(["client_id", "revoked_at"]);
            table.index(["expires_at"]);
        })
        .await?;

    tx.schema()
        .create("oauth_authorization_codes", |table| {
            table.uuid("id").primary();
            table.string("code_digest").unique();
            table
                .foreign_uuid("grant_id")
                .references("oauth_grants")
                .cascade_on_delete();
            table.text("redirect_uri");
            table.string("code_challenge");
            table.timestamp("issued_at");
            table.timestamp("expires_at");
            table.timestamp("consumed_at").nullable();
            table.timestamps();

            table.index(["grant_id"]);
            table.index(["expires_at"]);
        })
        .await?;

    tx.schema()
        .create("oauth_access_tokens", |table| {
            table.uuid("id").primary();
            table.string("token_digest").unique();
            table
                .foreign_uuid("grant_id")
                .references("oauth_grants")
                .cascade_on_delete();
            table.uuid("family_id");
            table.jsonb("scopes");
            table.timestamp("issued_at");
            table.timestamp("expires_at");
            table.timestamp("revoked_at").nullable();
            table.timestamps();

            table.index(["family_id"]);
            table.index(["grant_id"]);
            table.index(["expires_at"]);
        })
        .await?;

    tx.schema()
        .create("oauth_refresh_tokens", |table| {
            table.uuid("id").primary();
            table.string("token_digest").unique();
            table
                .foreign_uuid("grant_id")
                .references("oauth_grants")
                .cascade_on_delete();
            table.uuid("family_id");
            table.uuid("parent_id").nullable();
            table.uuid("replaced_by_id").nullable();
            table.jsonb("scopes");
            table.timestamp("issued_at");
            table.timestamp("expires_at");
            table.timestamp("consumed_at").nullable();
            table.timestamp("revoked_at").nullable();
            table.timestamps();

            table.index(["family_id"]);
            table.index(["grant_id"]);
            table.index(["expires_at"]);
        })
        .await?;

    tx.schema()
        .create("mcp_write_receipts", |table| {
            table.uuid("id").primary();
            table
                .foreign_uuid("grant_id")
                .references("oauth_grants")
                .cascade_on_delete();
            table.string("tool");
            table.uuid("request_id");
            table.string("args_digest");
            table.string("state");
            table.jsonb("outcome").nullable();
            table.timestamp("expires_at");
            table.timestamps();

            table.unique(["grant_id", "tool", "request_id"]);
            table.index(["expires_at"]);
        })
        .await?;

    tx.schema()
        .create("mcp_approvals", |table| {
            table.uuid("id").primary();
            table.string("approval_token").unique();
            table
                .foreign_uuid("grant_id")
                .references("oauth_grants")
                .cascade_on_delete();
            table.string("tool");
            table.uuid("request_id");
            table.foreign_uuid("actor_id").references("users").cascade_on_delete();
            table
                .foreign_uuid("client_id")
                .references("oauth_clients")
                .cascade_on_delete();
            table.string("args_digest");
            table.jsonb("affected_versions");
            table.text("review_payload").nullable();
            table.string("state");
            table.timestamp("expires_at");
            table.timestamp("decided_at").nullable();
            table.timestamp("consumed_at").nullable();
            table.timestamps();

            table.unique(["grant_id", "tool", "request_id"]);
            table.index(["actor_id", "state"]);
            table.index(["expires_at"]);
        })
        .await
}
