use laravel::db::Transaction;

/// MOBILE-B09: the codes that take a member from the phone's browser back to the app.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("app_sign_in_codes", |table| {
            table.uuid("id").primary();
            table
                .foreign_uuid("user_id")
                .index()
                .references("users")
                .cascade_on_delete();
            table.string("digest").unique();
            table.string("code_challenge");
            table.timestamp("expires_at").index();
            table.timestamps();
        })
        .await
}
