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
            table.text("search_text").default("");
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["deleted_at", "parent_id", "status"]);
            table.index(["due_date"]);

            // TASKS-I02: a task is never its own parent...
            table.check("tasks_parent_check", col("parent_id").is_null() | col("parent_id").ne(col("id")));
            // TASKS-I03: completed_at is set exactly when the status is completed...
            table.check(
                "tasks_completed_check",
                (col("status").eq("completed") & col("completed_at").is_not_null())
                    | (col("status").ne("completed") & col("completed_at").is_null()),
            );
        })
        .await
}
