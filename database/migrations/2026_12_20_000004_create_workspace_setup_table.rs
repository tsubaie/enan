use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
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
        .await
}
