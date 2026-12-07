use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("kpis", |table| {
            table.date("last_reminded_at").nullable();
            table
                .foreign_uuid("last_reminded_owner_id")
                .nullable()
                .references("people")
                .null_on_delete();
        })
        .await
}
