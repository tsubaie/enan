use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.string("name");
            table.string("email").unique();
            table.timestamp("email_verified_at").nullable();
            table.string("password");
            table.string("role").default("member");
            table.boolean("is_active").default(true);
            table.timestamp("last_login_at").nullable();
            table.timestamp("password_changed_at").nullable();
            table.string("google_id").nullable();
            table.remember_token();
            table.timestamps();

            table.index(["google_id"]);
        })
        .await?;

    tx.schema()
        .create("sessions", |table| {
            table.string("id").primary();
            table.uuid("user_id").nullable().index();
            table.string("ip_address").length(45).nullable();
            table.text("user_agent").nullable();
            table.long_text("payload");
            table.timestamp("last_activity").index();
        })
        .await
}
