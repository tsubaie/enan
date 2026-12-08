use laravel::db::{AnyTransaction, col};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("committee_decisions", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.foreign_uuid("committee_id").references("committees").cascade_on_delete();
            table.string("reference_code").length(64);
            table.string("title").length(500);
            table.text("rationale").nullable();
            table.date("decision_date");
            table.string("status").default("pending_implementation");
            table
                .foreign_uuid("source_note_id")
                .nullable()
                .references("notes")
                .null_on_delete();
            table.text("search_text").default("");
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.check(
                "committee_decisions_status_check",
                col("status").is_in(["pending_implementation", "implemented", "deferred", "superseded"]),
            );
        })
        .await?;

    for sql in [
        "CREATE UNIQUE INDEX committee_decisions_ref_unique_idx ON committee_decisions (committee_id, lower(reference_code)) WHERE deleted_at IS NULL",
        "CREATE INDEX committee_decisions_committee_date_idx ON committee_decisions (committee_id, decision_date DESC, created_at DESC) WHERE deleted_at IS NULL",
        "CREATE INDEX committee_decisions_search_index ON committee_decisions USING gin (search_text gin_trgm_ops)",
        "ALTER TABLE tasks ADD COLUMN decision_id UUID REFERENCES committee_decisions(id) ON DELETE SET NULL",
        "CREATE INDEX tasks_decision_id_idx ON tasks (decision_id) WHERE deleted_at IS NULL",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
