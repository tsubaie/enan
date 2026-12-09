use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("recovery_tokens", |table| {
            table.unique(["token_hash"]);
        })
        .await
}
