use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tasks", |table| {
            table.date("snoozed_until").nullable();
            table
                .foreign_uuid("snoozed_by")
                .nullable()
                .references("users")
                .null_on_delete();
        })
        .await?;

    for sql in [
        "ALTER TABLE tasks ADD CONSTRAINT tasks_snoozed_check \
         CHECK (completed_at IS NULL OR snoozed_until IS NULL)",
        "CREATE INDEX tasks_snoozed_until_index ON tasks (snoozed_until) \
         WHERE deleted_at IS NULL AND snoozed_until IS NOT NULL",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
