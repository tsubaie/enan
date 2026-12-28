use laravel::db::{AssertSqlSafe, Connection};

pub async fn migrate(conn: &Connection) -> laravel::Result<()> {
    // Version the expression so changing the linguistic rules cannot invalidate a live index...
    // `arabic_form` in `src/actions/search/lexical.rs` copies the first three rules to rank the matches.
    conn.query(r"
        CREATE OR REPLACE FUNCTION public.enan_terms_v1(input text) RETURNS text
        LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$
            SELECT regexp_replace(
                regexp_replace(
                    regexp_replace(
                        regexp_replace(
                            regexp_replace(
                                regexp_replace(translate(input, 'ؤئ', 'ءء'),
                                    '\m[وف]?([بك]?ال|لل)([ء-ي]{3,})\M', '\2', 'g'),
                                '\m[وف]?([ء-ي]{3,})ت(ها|هم|نا|ه)\M', '\1', 'g'),
                            '\m([ء-ي]{3,})(ات|ون|ين|ة|ه)\M', '\1', 'g'),
                        '\m([ء-ي]{2}ا[ء-ي])ي\M', '\1', 'g'),
                    '\m(م[ء-ي])ا([ء-ي])ي([ء-ي])\M', '\1\2و\3', 'g'),
                '\m([ء-ي]{2})ا([ء-ي]ي[ء-ي])\M', '\1\2', 'g')
        $$
    ").statement().await?;
    conn.query(r"
        CREATE OR REPLACE FUNCTION enan_document_v1(input text) RETURNS tsvector
        LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$
            SELECT setweight(to_tsvector('simple', split_part(input, chr(10), 1)), 'A')
                || setweight(to_tsvector('simple', input), 'B')
                || setweight(to_tsvector('simple', public.enan_terms_v1(input)), 'D')
        $$
    ").statement().await?;

    for table in ["tasks","notes","people","committees","committee_decisions","kpis"] {
        // An interrupted concurrent build leaves an invalid index that `IF NOT EXISTS` would keep.
        conn.query(AssertSqlSafe(format!("DROP INDEX CONCURRENTLY IF EXISTS {table}_terms_v1")))
            .statement().await?;
        conn.query(AssertSqlSafe(format!("CREATE INDEX CONCURRENTLY {table}_terms_v1 ON {table} USING gin (enan_document_v1(search_text))")))
            .statement().await?;
    }
    Ok(())
}
