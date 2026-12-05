use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("ai_credentials", |table| {
            table.uuid("id").primary();
            table.string("provider").unique();
            table.text("api_key");
            table.timestamps();
        })
        .await
}
