use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("comments", |table| {
            table.uuid("id").primary();
            table.string("entity_type");
            table.uuid("entity_id");
            table.text("body");
            table.timestamp("pinned_at").nullable();
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.index(["entity_type", "entity_id", "created_at"]);
        })
        .await?;

    tx.schema()
        .create("comment_likes", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("comment_id").references("comments").cascade_on_delete();
            table.foreign_uuid("user_id").references("users").cascade_on_delete();
            table.timestamps();

            table.unique(["comment_id", "user_id"]);
        })
        .await
}
