use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("tasks", |table| {
            table.timestamp("closed_at").nullable();
        })
        .await?;

    for sql in [
        "ALTER TABLE tasks ADD CONSTRAINT tasks_closed_check \
         CHECK ((status = 'closed' AND closed_at IS NOT NULL) OR (status <> 'closed' AND closed_at IS NULL))",
        "ALTER TABLE tasks DROP CONSTRAINT tasks_snoozed_check",
        "ALTER TABLE tasks ADD CONSTRAINT tasks_snoozed_check \
         CHECK ((completed_at IS NULL AND closed_at IS NULL) OR snoozed_until IS NULL)",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
