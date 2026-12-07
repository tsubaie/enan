use laravel::db::{AnyTransaction, col};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("access_scope").default("own");
            table.check("users_access_scope_check", col("access_scope").is_in(["own", "all"]));
        })
        .await?;

    tx.query("update users set access_scope = 'all' where role = 'admin'")
        .statement()
        .await?;

    Ok(())
}
