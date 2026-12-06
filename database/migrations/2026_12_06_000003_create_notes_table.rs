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
            table.jsonb("tags").default("[]");
            // COMM-I03: a committee is never removed for good while work names it, so nothing is cascaded.
            table.foreign_uuid("committee_id").nullable().references("committees").null_on_delete();
            table.timestamp("archived_at").nullable();
            table.text("search_text").default("");
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["note_date", "created_at", "id"]);
            table.index(["committee_id"]);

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
        .await?;

    tx.schema()
        .create("note_person", |table| {
            table.foreign_uuid("note_id").references("notes").cascade_on_delete();
            // People leave through the trash, never by a delete, so a note cannot lose one unseen.
            table.foreign_uuid("person_id").references("people").restrict_on_delete();

            table.unique(["note_id", "person_id"]);
            table.index(["person_id"]);
        })
        .await?;

    tx.query("CREATE INDEX notes_search_index ON notes USING gin (search_text gin_trgm_ops)")
        .statement()
        .await?;

    Ok(())
}
