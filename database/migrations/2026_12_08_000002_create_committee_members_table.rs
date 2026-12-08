use laravel::db::{AnyTransaction, col};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("committee_members", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.foreign_uuid("committee_id").references("committees").cascade_on_delete();
            table.foreign_uuid("person_id").references("people").restrict_on_delete();
            table.string("role").default("member");
            table.boolean("is_voting").default(true);
            table.date("term_start").nullable();
            table.date("term_end").nullable();
            table.integer("sort_order").default(0);
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.check(
                "committee_members_role_check",
                col("role").is_in(["chair", "vice_chair", "secretary", "member", "observer"]),
            );
        })
        .await?;

    for sql in [
        "CREATE UNIQUE INDEX committee_members_active_unique_idx ON committee_members (committee_id, person_id) WHERE deleted_at IS NULL",
        "CREATE INDEX committee_members_person_idx ON committee_members (person_id) WHERE deleted_at IS NULL",
        "CREATE INDEX committee_members_committee_idx ON committee_members (committee_id) WHERE deleted_at IS NULL",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
