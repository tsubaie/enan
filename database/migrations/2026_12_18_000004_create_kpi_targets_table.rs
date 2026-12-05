use laravel::db::{AnyTransaction, col};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("kpi_targets", |table| {
            table.uuid("id").primary();
            table.foreign_uuid("kpi_id").references("kpis").cascade_on_delete();
            table.integer("year");
            table.integer("period");
            table.decimal("target_value", 14, 4);
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["kpi_id", "year", "period"]);

            table.check("kpi_targets_period_check", col("period").between(1, 12));
            table.check("kpi_targets_year_check", col("year").between(1900, 2999));
        })
        .await?;

    // KPIS-I02: one live target a period. The schema builder has no partial indexes, so this is SQL...
    tx.query(
        "CREATE UNIQUE INDEX kpi_targets_period_unique ON kpi_targets (kpi_id, year, period) WHERE deleted_at IS NULL",
    )
    .statement()
    .await?;

    Ok(())
}
