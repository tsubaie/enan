use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("role").default("member");
            table.boolean("is_active").default(true);
            table.integer("revision").default(1);
            table.timestamp("last_login_at").nullable();
            table.timestamp("password_changed_at").nullable();
            table.string("google_id").nullable();

            table.index(["google_id"]);
        })
        .await?;

    // Until now every member could do everything and only the seed made members, so those who exist are administrators...
    tx.query("UPDATE users SET role = 'admin'").statement().await?;

    Ok(())
}
