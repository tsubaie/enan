use laravel::db::{self, Transaction};

/// ASST-B02: chats from before the AI was reminded from the saved turns left a second copy in the framework's tables,
/// with all its tools had read. The turns the reader sees are elsewhere and stay.
pub async fn migrate(_tx: &mut Transaction<'_>) -> laravel::Result<()> {
    db::query!(
        "DELETE FROM agent_conversation_messages WHERE conversation_id IN (
             SELECT id FROM agent_conversations
             WHERE id IN (SELECT conversation_id FROM assistant_threads)
                OR meta::jsonb ->> 'assistant_thread_id' IS NOT NULL
         )"
    )
    .delete()
    .await?;
    db::query!(
        "DELETE FROM agent_conversations
         WHERE id IN (SELECT conversation_id FROM assistant_threads)
            OR meta::jsonb ->> 'assistant_thread_id' IS NOT NULL"
    )
    .delete()
    .await?;
    db::query!("UPDATE assistant_threads SET conversation_id = NULL WHERE conversation_id IS NOT NULL")
        .statement()
        .await?;

    Ok(())
}
