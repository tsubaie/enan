use laravel::db::{self, Transaction};
use laravel::str::Uuid;

#[derive(db::FromRow)]
struct TaskText {
    id: Uuid,
    title: String,
    description: Option<String>,
    search_text: String,
}

/// SEARCH-B20: older sample tasks kept the factory's random title in their keyword index.
pub async fn migrate(_tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let mut after = Uuid::nil();
    loop {
        let rows = db::query!("SELECT id, title, description, search_text FROM tasks WHERE id > {after} ORDER BY id LIMIT 250")
            .select_as::<TaskText>().await?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            after = row.id;
            let expected = crate::support::tasks::search_text(&row.title, row.description.as_deref());
            if expected != row.search_text {
                db::query!("UPDATE tasks SET search_text = {expected} WHERE id = {row.id} AND search_text = {row.search_text}")
                    .statement().await?;
            }
        }
    }
    Ok(())
}
