use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("settings", |table| {
            table.uuid("id").primary();
            table.string("key");
            // Whose value this is: `workspace`, or a member's id for one of their own preferences.
            table.string("owner").default("workspace");
            table.json("value");
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.timestamps();

            table.unique(["key", "owner"]);
        })
        .await
}
