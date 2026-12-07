use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for sql in [
        "create index people_deleted_op_id_index on people (deleted_op_id) where deleted_op_id is not null",
        "create index committees_deleted_op_id_index on committees (deleted_op_id) where deleted_op_id is not null",
        "create index notes_deleted_op_id_index on notes (deleted_op_id) where deleted_op_id is not null",
        "create index tasks_deleted_op_id_index on tasks (deleted_op_id) where deleted_op_id is not null",
        "create index objectives_deleted_op_id_index on objectives (deleted_op_id) where deleted_op_id is not null",
        "create index kpis_deleted_op_id_index on kpis (deleted_op_id) where deleted_op_id is not null",
        "create index kpi_readings_deleted_op_id_index on kpi_readings (deleted_op_id) where deleted_op_id is not null",
        "create index kpi_targets_deleted_op_id_index on kpi_targets (deleted_op_id) where deleted_op_id is not null",
    ] {
        tx.query(sql).statement().await?;
    }

    tx.schema()
        .alter("notifications", |table| {
            table.index(["subject_id"]);
        })
        .await?;

    tx.schema()
        .alter("task_completions", |table| {
            table.index(["root_task_id"]);
        })
        .await?;

    tx.schema()
        .alter("task_completion_items", |table| {
            table.index(["task_id"]);
        })
        .await
}
