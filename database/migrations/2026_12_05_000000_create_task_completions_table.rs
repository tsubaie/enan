use laravel::db::AnyTransaction;

// TASKS-B02a: a completion records each row it changed and its prior status, so Undo is exact...
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("task_completions", |table| {
            // The operation id the reader's Undo names...
            table.uuid("id").primary();
            table.foreign_uuid("root_task_id").references("tasks").cascade_on_delete();
            table.foreign_uuid("actor_id").nullable().references("users").null_on_delete();
            table.timestamp("undone_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("task_completion_items", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("completion_id").references("task_completions").cascade_on_delete();
            table.foreign_uuid("task_id").references("tasks").cascade_on_delete();
            table.string("previous_status");
            // TASKS-B02b: Undo is refused once the row has moved past this revision...
            table.integer("completed_revision");
            table.timestamps();

            table.index(["completion_id"]);
        })
        .await
}
