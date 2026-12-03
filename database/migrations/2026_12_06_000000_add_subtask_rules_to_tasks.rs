use laravel::db::AnyTransaction;

// The schema builder has no triggers or partial unique indexes, so these are SQLite's own SQL...

// TASKS-I01: one level deep. A task with a parent is a leaf, and its parent is a root...
macro_rules! depth_check {
    ($name:literal, $event:literal) => {
        concat!(
            "CREATE TRIGGER ",
            $name,
            " BEFORE ",
            $event,
            " ON tasks FOR EACH ROW
            WHEN NEW.parent_id IS NOT NULL AND (
                EXISTS (SELECT 1 FROM tasks WHERE id = NEW.parent_id AND parent_id IS NOT NULL) OR
                EXISTS (SELECT 1 FROM tasks WHERE parent_id = NEW.id)
            )
            BEGIN
                SELECT RAISE(ABORT, 'TASKS-I01 depth one required');
            END"
        )
    };
}

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    let statements = [
        depth_check!("tasks_depth_check_insert", "INSERT"),
        depth_check!("tasks_depth_check_update", "UPDATE OF parent_id"),
        // TASKS-I05: one row per checklist position; top-level tasks are never listed by position...
        "CREATE UNIQUE INDEX tasks_subtask_order_unique ON tasks (parent_id, sort_order) \
         WHERE parent_id IS NOT NULL AND deleted_at IS NULL",
    ];

    for sql in statements {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
