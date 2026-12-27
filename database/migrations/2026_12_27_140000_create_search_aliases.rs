use laravel::db::{self, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("search_aliases", |table| {
            table.string("entity_type");
            table.uuid("entity_id");
            table.big_integer("source_revision");
            table.string("profile");
            table.string("content_hash");
            table.text("terms");
            table.integer("failures").default(0);
            table.timestamp("updated_at");
            table.unique(["entity_type", "entity_id"]);
        })
        .await?;
    db::query!(
        tx,
        "CREATE INDEX search_aliases_terms ON search_aliases USING gin (enan_document_v1(terms))"
    )
    .statement()
    .await?;
    // Keep the backfill and the worker on the same bounded, record-local allowlist.
    db::query!(tx, "CREATE VIEW search_alias_sources AS
        SELECT 'task'::text AS entity_type, id AS entity_id, revision AS source_revision,
            left(concat_ws(chr(10),title,description),1200) AS body FROM tasks t
            WHERE deleted_at IS NULL AND (parent_id IS NULL OR EXISTS
                (SELECT 1 FROM tasks p WHERE p.id=t.parent_id AND p.deleted_at IS NULL))
        UNION ALL SELECT 'note',id,revision,left(concat_ws(chr(10),title,content),1200)
            FROM notes WHERE deleted_at IS NULL
        UNION ALL SELECT 'person',id,revision,left(concat_ws(chr(10),full_name,display_name,role_title,organization),1200)
            FROM people WHERE deleted_at IS NULL
        UNION ALL SELECT 'committee',id,revision,left(concat_ws(chr(10),name,description),1200)
            FROM committees WHERE deleted_at IS NULL
        UNION ALL SELECT 'committee_decision',d.id,d.revision,left(concat_ws(chr(10),d.title,d.rationale),1200)
            FROM committee_decisions d JOIN committees c ON c.id=d.committee_id
            WHERE d.deleted_at IS NULL AND c.deleted_at IS NULL
        UNION ALL SELECT 'kpi',id,revision,left(concat_ws(chr(10),name,category,notes),1200)
            FROM kpis WHERE deleted_at IS NULL").statement().await?;
    Ok(())
}
