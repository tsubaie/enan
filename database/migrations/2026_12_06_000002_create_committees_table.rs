use laravel::db::{AnyTransaction, col};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("committees", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.string("name").length(500);
            table.text("description").nullable();
            table.string("ownership").length(500).nullable();
            table.string("scope").default("internal");
            table.string("status").default("active");
            table.integer("sort_order").default(0);
            table.text("search_text").default("");
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["status", "deleted_at"]);

            table.check("committees_scope_check", col("scope").is_in(["internal", "external"]));
            table.check("committees_status_check", col("status").is_in(["active", "archived"]));
        })
        .await?;

    // COMM-I01. The schema builder has no expression, partial or trigram indexes, so these are PostgreSQL's own SQL...
    for sql in [
        "CREATE UNIQUE INDEX committees_name_unique ON committees (lower(name)) WHERE deleted_at IS NULL",
        "CREATE INDEX committees_search_index ON committees USING gin (search_text gin_trgm_ops)",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
