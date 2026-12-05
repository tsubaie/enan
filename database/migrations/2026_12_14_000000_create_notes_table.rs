use laravel::db::{AnyTransaction, col};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notes", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.string("title").length(500);
            table.text("content").nullable();
            table.string("note_type").nullable();
            table.date("note_date");
            table.json("tags").default("[]");
            table.timestamp("archived_at").nullable();
            table.text("search_text").default("");
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["note_date", "created_at", "id"]);

            table.check(
                "notes_type_check",
                col("note_type").is_null()
                    | col("note_type").is_in([
                        "board_meeting",
                        "executive_meeting",
                        "sector_meeting",
                        "one_on_one",
                        "personal",
                        "other",
                    ]),
            );
            table.check("notes_tags_check", col("tags").json_length().le(10));
        })
        .await
}
