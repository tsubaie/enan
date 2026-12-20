use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("google_settings", |table| {
            table.uuid("id").primary();
            table.string("client_id");
            table.text("client_secret");
            table.timestamps();
        })
        .await?;

    tx.query("CREATE UNIQUE INDEX google_settings_one_row ON google_settings ((true))")
        .statement()
        .await?;

    Ok(())
}
