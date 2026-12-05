use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("people", |table| {
            table.string("initials").length(3).nullable();
        })
        .await
}
