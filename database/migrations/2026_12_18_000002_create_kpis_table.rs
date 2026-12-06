use laravel::db::{AnyTransaction, col};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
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
        .await
}
