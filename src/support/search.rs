use laravel::db::{self, AssertSqlSafe, Transaction};
use laravel::str::Uuid;
use unicode_normalization::UnicodeNormalization;

use crate::actions::committees::decision_search_text;
use crate::support::{committees, kpis, notes, people, tasks};

fn ascii_digit(digit: char, zero: char) -> char {
    char::from_digit(u32::from(digit) - u32::from(zero), 10).unwrap_or(digit)
}

pub fn normalize(text: &str) -> String {
    // NFKC first: presentation forms and full-width letters become the letters people type...
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|letter| !matches!(letter, '\u{064b}'..='\u{065f}' | '\u{066a}'..='\u{0670}' | '\u{0640}'))
        .map(|letter| match letter {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            // Arabic-Indic and Persian digits are found by either way of typing a number.
            digit @ '٠'..='٩' => ascii_digit(digit, '٠'),
            digit @ '۰'..='۹' => ascii_digit(digit, '۰'),
            other => other,
        })
        .collect()
}

#[derive(db::FromRow)]
struct Stored {
    id: Uuid,
    search_text: String,
    record: db::Json<serde_json::Value>,
}

/// SEARCH-B26: the index of records written while `normalize` dropped native digits. Revisions and
/// timestamps stay as they were.
pub async fn repair_native_digits(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for table in ["tasks", "notes", "people", "committees", "committee_decisions", "kpis"] {
        let mut after = Uuid::nil();
        loop {
            let rows: Vec<Stored> = tx
                .query(AssertSqlSafe(format!(
                    "SELECT id, search_text, to_jsonb(t) AS record FROM {table} t
                    WHERE id > $1 AND t::text ~ '[٠-٩۰-۹]' ORDER BY id LIMIT 250"
                )))
                .bind(after)
                .select_as()
                .await?;
            let Some(last) = rows.last() else { break };
            after = last.id;
            for row in rows {
                let expected = rebuilt(table, &row.record.0);
                if expected != row.search_text {
                    tx.query(AssertSqlSafe(format!(
                        "UPDATE {table} SET search_text = $1 WHERE id = $2 AND search_text = $3"
                    )))
                    .bind(expected)
                    .bind(row.id)
                    .bind(row.search_text)
                    .statement()
                    .await?;
                }
            }
        }
    }
    Ok(())
}

fn rebuilt(table: &str, record: &serde_json::Value) -> String {
    let text = |key: &str| record[key].as_str();
    let required = |key: &str| text(key).unwrap_or_default();
    match table {
        "tasks" => tasks::search_text(required("title"), text("description")),
        "notes" => {
            let tags: Vec<String> = serde_json::from_value(record["tags"].clone()).unwrap_or_default();
            notes::search_text(required("title"), text("content"), &tags)
        }
        "people" => people::search_text(
            required("full_name"),
            ["display_name", "organization", "role_title", "email"].map(text),
        ),
        "committees" => committees::search_text(required("name"), text("description"), text("ownership")),
        "committee_decisions" => decision_search_text(required("reference_code"), required("title"), text("rationale")),
        _ => kpis::search_text(required("name"), text("category"), text("notes")),
    }
}
