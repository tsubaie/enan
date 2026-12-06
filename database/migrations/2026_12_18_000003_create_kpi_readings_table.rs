use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("kpi_readings", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.foreign_uuid("kpi_id").references("kpis").cascade_on_delete();
            table.date("reading_date");
            table.decimal("value", 14, 4);
            table.string("note").length(2000).nullable();
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["kpi_id", "reading_date"]);
        })
        .await?;

    // KPIS-I01: one live reading a date. The schema builder has no partial indexes, so this is SQL...
    tx.query(
        "CREATE UNIQUE INDEX kpi_readings_date_unique ON kpi_readings (kpi_id, reading_date) WHERE deleted_at IS NULL",
    )
    .statement()
    .await?;

    Ok(())
}
