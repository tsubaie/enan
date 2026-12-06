use laravel::db::{AnyTransaction, col};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("objectives", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.string("name").length(500);
            table.text("description").nullable();
            table.integer("sort_order").default(0);
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["sort_order", "id"]);
        })
        .await?;

    tx.schema()
        .create("kpis", |table| {
            table.uuid("id").primary();
            table.integer("revision").default(1);
            table.string("name").length(500);
            table.string("unit").default("count");
            table.string("direction").default("higher");
            table.string("frequency").default("quarterly");
            table.string("category").length(100).nullable();
            // KPIS-B06: an objective leaves through the trash, so a KPI keeps naming it.
            table.foreign_uuid("objective_id").nullable().references("objectives").null_on_delete();
            table.foreign_uuid("owner_id").nullable().references("people").null_on_delete();
            table.text("notes").nullable();
            table.integer("sort_order").default(0);
            table.boolean("reminders_enabled").default(true);
            table.text("search_text").default("");
            table.foreign_uuid("created_by").nullable().references("users").null_on_delete();
            table.foreign_uuid("updated_by").nullable().references("users").null_on_delete();
            table.uuid("deleted_op_id").nullable();
            table.timestamps();
            table.soft_deletes();

            table.index(["objective_id"]);
            table.index(["owner_id"]);

            table.check("kpis_direction_check", col("direction").is_in(["higher", "lower"]));
            table.check(
                "kpis_unit_check",
                col("unit").is_in(["count", "percent", "sar", "usd", "points"]),
            );
            table.check(
                "kpis_frequency_check",
                col("frequency").is_in(["monthly", "quarterly", "annual"]),
            );
        })
        .await?;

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

    // The schema builder has no partial or trigram indexes, so these are PostgreSQL's own SQL...
    for sql in [
        // KPIS-I01: one live reading a date.
        "CREATE UNIQUE INDEX kpi_readings_date_unique ON kpi_readings (kpi_id, reading_date) WHERE deleted_at IS NULL",
        // KPIS-I02: one live target a period.
        "CREATE UNIQUE INDEX kpi_targets_period_unique ON kpi_targets (kpi_id, year, period) WHERE deleted_at IS NULL",
        "CREATE INDEX kpis_search_index ON kpis USING gin (search_text gin_trgm_ops)",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
