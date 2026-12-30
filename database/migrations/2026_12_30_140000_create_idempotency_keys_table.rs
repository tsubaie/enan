use laravel::db::Transaction;

/// MOBILE-B20: the edits a phone already made, so that one sent again is not made twice.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("idempotency_keys", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("user_id").references("users").cascade_on_delete();
            table.uuid("key");
            table.string("digest");
            table.uuid("record_id");
            table.timestamp("created_at").index();
            table.timestamp("updated_at");
            table.unique(["user_id", "key"]);
        })
        .await
}
