use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("audit_log", |table| {
            table.json("details").nullable();

            table.index(["created_at"]);
        })
        .await
}
