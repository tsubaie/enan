use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("objectives", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.string("name").length(500);
            table.text("description").nullable();
            table.integer("sort_order").default(0);
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["sort_order", "id"]);
        })
        .await
}
