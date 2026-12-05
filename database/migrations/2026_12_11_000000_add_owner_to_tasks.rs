use laravel::db::AnyConnection;

// SQLite adds a foreign key by rebuilding the table, which it refuses inside a transaction while completions point at tasks...
pub async fn migrate(db: &AnyConnection) -> laravel::Result<()> {
    if db.schema().has_column("tasks", "owner_id").await? {
        return Ok(());
    }

    db.schema()
        .alter("tasks", |table| {
            table.foreign_uuid("owner_id").nullable().references("people").null_on_delete();

            table.index(["owner_id"]);
        })
        .await
}
