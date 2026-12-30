use laravel::db::Transaction;

/// ADR 0077: the framework's own table, written out because its macro expects users with integer IDs.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("personal_access_tokens", |table| {
            table.id();
            table
                .foreign_uuid("user_id")
                .index()
                .references("users")
                .cascade_on_delete();
            table.string("name");
            table.string("token").length(64);
            table.text("scopes");
            table.timestamp("last_used_at").nullable();
            table.timestamp("expires_at").nullable().index();
            table.timestamp("created_at");
        })
        .await
}
