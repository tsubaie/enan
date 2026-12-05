use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("note_person", |table| {
            table.foreign_uuid("note_id").references("notes").cascade_on_delete();
            // People leave through the trash, never by a delete, so a note cannot lose one unseen.
            table.foreign_uuid("person_id").references("people").restrict_on_delete();

            table.unique(["note_id", "person_id"]);
            table.index(["person_id"]);
        })
        .await
}
