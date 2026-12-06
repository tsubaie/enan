use laravel::db::{AnyTransaction, col};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tasks", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.string("title").length(500);
            table.text("description").nullable();
            table.string("status").default("inbox");
            table.string("priority").nullable();
            table.date("due_date").nullable();
            table.timestamp("completed_at").nullable();
            table.foreign_uuid("parent_id").nullable().references("tasks").null_on_delete();
            table.integer("sort_order").default(0);
            table.foreign_uuid("owner_id").nullable().references("people").null_on_delete();
            table.foreign_uuid("source_note_id").nullable().references("notes").null_on_delete();
            // COMM-I03: a committee is never removed for good while work names it, so nothing is cascaded.
            table.foreign_uuid("committee_id").nullable().references("committees").null_on_delete();
            table.text("search_text").default("");
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["deleted_at", "parent_id", "status"]);
            table.index(["due_date"]);
            table.index(["owner_id"]);
            table.index(["source_note_id"]);
            table.index(["committee_id"]);

            table.check("tasks_parent_check", col("parent_id").is_null() | col("parent_id").ne(col("id")));
            table.check(
                "tasks_completed_check",
                (col("status").eq("completed") & col("completed_at").is_not_null())
                    | (col("status").ne("completed") & col("completed_at").is_null()),
            );
        })
        .await?;

    // The schema builder has no triggers, partial or trigram indexes, so these are PostgreSQL's own SQL...
    for sql in [
        // TASKS-I01: a subtask has no subtasks, and a task that has them is nobody's subtask.
        "CREATE FUNCTION tasks_depth_check() RETURNS trigger LANGUAGE plpgsql AS $$
        BEGIN
            IF NEW.parent_id IS NOT NULL AND (
                EXISTS (SELECT 1 FROM tasks WHERE id = NEW.parent_id AND parent_id IS NOT NULL) OR
                EXISTS (SELECT 1 FROM tasks WHERE parent_id = NEW.id)
            ) THEN
                RAISE EXCEPTION 'TASKS-I01 depth one required' USING ERRCODE = 'check_violation';
            END IF;
            RETURN NEW;
        END
        $$",
        "CREATE TRIGGER tasks_depth_check BEFORE INSERT OR UPDATE OF parent_id ON tasks \
         FOR EACH ROW EXECUTE FUNCTION tasks_depth_check()",
        "CREATE UNIQUE INDEX tasks_subtask_order_unique ON tasks (parent_id, sort_order) \
         WHERE parent_id IS NOT NULL AND deleted_at IS NULL",
        "CREATE INDEX tasks_search_index ON tasks USING gin (search_text gin_trgm_ops)",
    ] {
        tx.query(sql).statement().await?;
    }

    tx.schema()
        .create("task_completions", |table| {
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
            table.integer("completed_revision");
            table.timestamps();

            table.index(["completion_id"]);
        })
        .await
}
