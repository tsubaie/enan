use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // Older records have no reliable implementation date. Leave them undated.
    tx.schema()
        .alter("committee_decisions", |table| {
            table.timestamp("implemented_at").nullable();
        })
        .await
}
