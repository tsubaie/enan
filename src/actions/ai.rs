use laravel::http::client;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};
use laravel::{cache, db};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::actions::audit;
use crate::config::services::OpenRouter;
use crate::models::{AiCredential, AiCredentialPolicy, AuditEntry, User};

const CONNECTION: &str = "ai.connection";

/// ADMIN-B24: what the page may know about the key: where it comes from, never the key.
#[derive(Debug, Serialize)]
pub struct AiStatus {
    /// `saved` (set here), `environment` (set on the server) or `none`.
    pub source: &'static str,
    pub connection: Connection,
}

/// ADMIN-B24: the last connection test, apart from whether a key is saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Connection {
    /// `untested`, `ok` or `failed`.
    pub state: String,
    pub checked_at: Option<Timestamp>,
    /// Why it failed, by cause: `invalid_key`, `billing`, `rate_limit`, `network` or `provider`.
    pub error: Option<String>,
}

#[laravel::input]
#[validate(authorize(AiCredentialPolicy::update))]
pub struct SaveKey {
    #[validate(required, min_length(8), max_length(512))]
    pub api_key: String,
}

async fn key() -> laravel::Result<Option<(String, &'static str)>> {
    match AiCredential::first_where(AiCredential::provider.eq(AiCredential::OPENROUTER)).await {
        Ok(Some(saved)) => return Ok(Some((saved.api_key.into_inner(), "saved"))),
        Ok(None) => {}
        // A key sealed with an application key the server no longer has counts as no saved key,
        // so the page still opens and the key can be saved again.
        Err(_) if AiCredential::query().exists().await? => {}
        Err(error) => return Err(error),
    }

    Ok(laravel::config()
        .section::<OpenRouter>()
        .api_key
        .clone()
        .map(|key| (key, "environment")))
}

pub async fn status() -> laravel::Result<AiStatus> {
    Ok(AiStatus {
        source: key().await?.map_or("none", |(_, source)| source),
        connection: cache::get(CONNECTION).await?.unwrap_or(Connection {
            state: "untested".to_owned(),
            checked_at: None,
            error: None,
        }),
    })
}

/// ADMIN-B24: saves or replaces the key, sealed. A new key has not been tested.
pub async fn save_key(actor: &User, input: SaveKey) -> laravel::Result<()> {
    db::transaction(async |_| {
        // Replaced without being read: the saved key may no longer be readable.
        AiCredential::query().delete().await?;
        create!(AiCredential {
            provider: AiCredential::OPENROUTER,
            api_key: input.api_key.clone(),
        })
        .await?;

        // Audited without the key.
        audit::record_change(Some(actor), "ai_credentials.saved", AuditEntry::WORKSPACE, json!({})).await
    })
    .await?;

    cache::forget(CONNECTION).await?;

    Ok(())
}

/// ADMIN-B24: removing the saved key hands the connection back to the server's own.
pub async fn remove_key(actor: &User) -> laravel::Result<()> {
    db::transaction(async |_| {
        AiCredential::query().delete().await?;

        audit::record_change(Some(actor), "ai_credentials.removed", AuditEntry::WORKSPACE, json!({})).await
    })
    .await?;

    cache::forget(CONNECTION).await?;

    Ok(())
}

/// ADMIN-B23: one request to the provider's key endpoint, ten seconds, no retry. The answer is a
/// cause in a word, never the provider's own text.
pub async fn test() -> laravel::Result<Connection> {
    let error = match key().await? {
        None => Some("invalid_key"),
        Some((key, _)) => {
            let config = laravel::config();
            let url = format!("{}/key", config.section::<OpenRouter>().url.trim_end_matches('/'));

            match client::get(url).token(key).timeout(10.seconds()).await {
                Err(_) => Some("network"),
                Ok(response) => match response.status().as_u16() {
                    200 => match response.json::<Value>() {
                        Ok(body) if exhausted(&body) => Some("billing"),
                        Ok(body) if body.get("data").is_some_and(Value::is_object) => None,
                        _ => Some("provider"),
                    },
                    401 | 403 => Some("invalid_key"),
                    402 => Some("billing"),
                    429 => Some("rate_limit"),
                    _ => Some("provider"),
                },
            }
        }
    };
    let connection = Connection {
        state: if error.is_none() { "ok" } else { "failed" }.to_owned(),
        checked_at: Some(laravel::now().timestamp()),
        error: error.map(str::to_owned),
    };

    cache::put(CONNECTION, &connection, 365.days()).await?;

    Ok(connection)
}

/// A key whose limit is spent answers 200 with nothing remaining.
fn exhausted(body: &Value) -> bool {
    body.pointer("/data/limit_remaining")
        .and_then(Value::as_f64)
        .is_some_and(|remaining| remaining <= 0.0)
}
