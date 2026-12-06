use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notifications", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("user_id").references("users").cascade_on_delete();
            table.string("kind");
            table.string("subject_type");
            table.uuid("subject_id");
            table.foreign_uuid("actor_id").nullable().references("users").null_on_delete();
            table.timestamp("read_at").nullable();
            table.timestamps();

            table.index(["user_id", "read_at", "created_at"]);
        })
        .await?;

    // NOTIF-I02: one unread line a member, a kind and a record. The schema builder has no partial index...
    tx.query(
        "create unique index notifications_unread_subject_unique \
         on notifications (user_id, kind, subject_id) where read_at is null",
    )
    .statement()
    .await?;

    Ok(())
}
