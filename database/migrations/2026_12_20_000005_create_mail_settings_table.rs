use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("mail_settings", |table| {
            table.uuid("id").primary();
            table.string("host");
            table.integer("port");
            table.string("username").default("");
            table.text("password").nullable();
            table.string("from_address");
            table.timestamps();
        })
        .await
}
