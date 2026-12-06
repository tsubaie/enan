use laravel::db::AnyConnection;

// SQLite adds a foreign key by rebuilding the table, which it refuses inside a transaction while tasks point at people...
pub async fn migrate(db: &AnyConnection) -> laravel::Result<()> {
    if db.schema().has_column("people", "user_id").await? {
        return Ok(());
    }

    db.schema()
        .alter("people", |table| {
            table.foreign_uuid("user_id").nullable().references("users").null_on_delete();

            table.unique(["user_id"]);
        })
        .await
}
