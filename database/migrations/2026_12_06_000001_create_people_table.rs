use laravel::db::{AnyTransaction, col};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("people", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.string("full_name").length(500);
            table.string("display_name").length(500).nullable();
            table.string("honorific").length(500).nullable();
            table.string("organization").length(500).nullable();
            table.string("role_title").length(500).nullable();
            table.string("kind").default("external");
            table.string("email").length(500).nullable();
            table.string("phone").length(500).nullable();
            table.text("notes").nullable();
            table.jsonb("tags").default("[]");
            table.boolean("is_assignable").default(false);
            table.integer("color_hue").nullable();
            table.string("initials").length(3).nullable();
            table.foreign_uuid("user_id").nullable().references("users").null_on_delete();
            table.text("search_text").default("");
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["deleted_at", "kind"]);
            table.unique(["user_id"]);

            table.check("people_kind_check", col("kind").is_in(["internal", "external"]));
        })
        .await?;

    // The schema builder has no expression or trigram indexes, so these are PostgreSQL's own SQL...
    for sql in [
        "CREATE INDEX people_name_index ON people (lower(full_name), id)",
        "CREATE INDEX people_search_index ON people USING gin (search_text gin_trgm_ops)",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
