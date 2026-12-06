use laravel::db::AnyConnection;

// SQLite adds a foreign key by rebuilding the table, which it refuses inside a transaction while other tables point at these...
pub async fn migrate(db: &AnyConnection) -> laravel::Result<()> {
    for table in ["tasks", "notes"] {
        if db.schema().has_column(table, "committee_id").await? {
            continue;
        }

        db.schema()
            .alter(table, |table| {
                // COMM-I03: a committee is never removed for good while work names it, so nothing is cascaded.
                table.foreign_uuid("committee_id").nullable().references("committees").null_on_delete();

                table.index(["committee_id"]);
            })
            .await?;
    }

    Ok(())
}
