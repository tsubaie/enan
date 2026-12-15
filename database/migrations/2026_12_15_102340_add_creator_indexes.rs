use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for name in ["tasks", "notes", "kpis", "committees"] {
        tx.schema()
            .alter(name, |table| {
                table.index(["created_by"]);
            })
            .await?;
    }

    Ok(())
}
