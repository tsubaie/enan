use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("assistant_threads", |table| {
            table.timestamp("deleted_at").nullable();
            table.index(["user_id", "deleted_at", "last_activity_at"]);
        })
        .await
}
