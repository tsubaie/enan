use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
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
