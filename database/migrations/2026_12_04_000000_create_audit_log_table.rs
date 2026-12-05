use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("audit_log", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("actor_id").nullable().references("users").null_on_delete();
            table.string("action");
            table.uuid("subject_id");
            table.text("reason").nullable();
            table.timestamps();

            table.index(["subject_id", "created_at"]);
        })
        .await
}
