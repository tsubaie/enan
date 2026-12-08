use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    for sql in [
        "ALTER TABLE committee_members ADD COLUMN name VARCHAR(500) NOT NULL DEFAULT ''",
        "UPDATE committee_members cm SET name = p.full_name FROM people p WHERE cm.person_id = p.id",
        "ALTER TABLE committee_members ALTER COLUMN name DROP DEFAULT",
        "DROP INDEX IF EXISTS committee_members_active_unique_idx",
        "DROP INDEX IF EXISTS committee_members_person_idx",
        "ALTER TABLE committee_members DROP COLUMN person_id",
        "ALTER TABLE committee_members DROP COLUMN is_voting",
        "ALTER TABLE committee_members DROP COLUMN term_start",
        "ALTER TABLE committee_members DROP COLUMN term_end",
        "CREATE UNIQUE INDEX committee_members_name_unique_idx ON committee_members (committee_id, lower(name)) WHERE deleted_at IS NULL",
    ] {
        tx.query(sql).statement().await?;
    }

    Ok(())
}
