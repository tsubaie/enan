use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("recovery_tokens", |table| {
            table.unique(["token_hash"]);
        })
        .await
}
