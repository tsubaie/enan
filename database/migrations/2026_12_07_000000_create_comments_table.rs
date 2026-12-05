use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("comments", |table| {
            table.uuid("id").primary();
            table.string("entity_type");
            table.uuid("entity_id");
            table.text("body");
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.index(["entity_type", "entity_id", "created_at"]);
        })
        .await
}
