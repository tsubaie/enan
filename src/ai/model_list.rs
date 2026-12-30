//! AI-B11: the models a provider offers, read from its own list with the saved key and kept for a day.

use laravel::cache;
use laravel::http::client;
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::task;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ai::capabilities::{self, ModelPricing};
use crate::ai::egress::{self, ValidatedEndpoint};
use crate::ai::providers;
use crate::models::{AiConnection, AiModality, AiProviderKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedModel {
    pub modality: AiModality,
    pub model: String,
    pub label: String,
    pub retires_on: Option<String>,
    /// Only for providers that publish prices with their list.
    pub pricing: Option<ModelPricing>,
}

/// Every model offered by the connected providers.
/// A provider that cannot be listed is left out, so Administration falls back to the built-in models.
pub async fn for_connections() -> laravel::Result<Vec<(AiProviderKind, Vec<ListedModel>)>> {
    let policy = providers::live_policy().await?;
    let loaded = providers::load_all_connections().await?;

    for_loaded_connections(&loaded, policy.local_only).await
}

/// Concurrent model-list fetch for already-loaded provider connections (AI-B11).
pub async fn for_loaded_connections(
    loaded: &[(AiProviderKind, Option<AiConnection>)],
    local_only: bool,
) -> laravel::Result<Vec<(AiProviderKind, Vec<ListedModel>)>> {
    let targets: Vec<(AiProviderKind, ValidatedEndpoint, String)> = loaded
        .iter()
        .filter_map(|(provider, saved)| {
            let connection = saved.as_ref()?;
            let endpoint = egress::validate_endpoint(*provider, connection.base_url.as_deref(), local_only).ok()?;
            let key = connection
                .api_key
                .as_ref()
                .map(|sealed| sealed.clone().into_inner())
                .unwrap_or_default();
            if *provider == AiProviderKind::Elevenlabs || (provider.requires_api_key() && key.is_empty()) {
                return None;
            }
            Some((*provider, endpoint, key))
        })
        .collect();

    let fetched = task::map(targets, 6, async |(provider, endpoint, key)| {
        let cached = cache::remember(&cache_key(provider, &endpoint), 1.day(), async || {
            fetch(provider, &endpoint, &key).await
        })
        .await;

        let models = match cached {
            Ok(models) if !models.is_empty() => Some(models),
            Ok(_) => None,
            // AI-B10: no upstream body or key in the log.
            Err(_) => {
                tracing::warn!(provider = provider.as_str(), "AI model list unavailable");
                None
            }
        };

        Ok::<_, laravel::Error>(models.map(|models| (provider, models)))
    })
    .await?;

    Ok(fetched.into_iter().flatten().collect())
}

/// AI-B02: asks the provider whether it accepts this key, before anything is saved. The error is a
/// safe code, never the provider's words.
pub async fn verify(provider: AiProviderKind, endpoint: &ValidatedEndpoint, key: &str) -> Result<(), &'static str> {
    // OpenRouter's model list is public, so only the key's own page proves the key.
    let path = if provider == AiProviderKind::Openrouter {
        "key"
    } else {
        "models"
    };
    let response = request(provider, &format!("{}/{path}", endpoint.canonical_url), key)
        .await
        .map_err(|error| providers::classify_provider_error(&error.into()))?;

    match response.status().as_u16() {
        200..=299 => Ok(()),
        // Some self-hosted servers have no list at all.
        404 if !provider.requires_api_key() => Ok(()),
        400 if provider == AiProviderKind::Gemini => Err("auth"),
        // Its keys are limited to what they were made for, and a real one may not read this list.
        401 | 403 if provider == AiProviderKind::Elevenlabs && response.text().contains("_permissions") => {
            Err("key_permissions")
        }
        status => Err(providers::classify_status(Some(status))),
    }
}

fn request(provider: AiProviderKind, url: &str, key: &str) -> client::PendingRequest {
    let request = client::get(url).timeout(8.seconds());

    match provider {
        AiProviderKind::Anthropic => request
            .header("x-api-key", key)
            .header("anthropic-version", "2023-06-01")
            .query([("limit", "1000")]),
        AiProviderKind::Gemini => request.header("x-goog-api-key", key).query([("pageSize", "1000")]),
        AiProviderKind::Elevenlabs => request.header("xi-api-key", key),
        _ if key.is_empty() => request,
        _ => request.token(key),
    }
}

/// Drop a stored list, so a new key or endpoint is read at once.
pub async fn forget(provider: AiProviderKind, endpoint: &ValidatedEndpoint) -> laravel::Result<()> {
    cache::forget(&cache_key(provider, endpoint)).await?;

    Ok(())
}

/// The price used for admission and accounting, and whether it is our high estimate.
/// Refreshes a cold cache once for providers that publish prices in their model list (OpenRouter)
/// so runtime admission never silently falls back to the high estimate after a cache expiry or flush.
pub async fn price(
    provider: AiProviderKind,
    modality: AiModality,
    model: &str,
    endpoint: &ValidatedEndpoint,
    api_key: Option<&str>,
) -> laravel::Result<(ModelPricing, bool)> {
    if let Some(known) = capabilities::known_pricing(provider, modality, model, endpoint.is_local) {
        return Ok((known, false));
    }

    let key = cache_key(provider, endpoint);
    let models = match cache::get::<Vec<ListedModel>>(&key).await? {
        Some(models) => models,
        None if provider == AiProviderKind::Openrouter => match api_key.filter(|k| !k.is_empty()) {
            Some(secret) => cache::remember(&key, 1.day(), async || fetch(provider, endpoint, secret).await)
                .await
                .unwrap_or_default(),
            None => Vec::new(),
        },
        None => Vec::new(),
    };

    let listed = models
        .into_iter()
        .find(|entry| entry.modality == modality && entry.model == model)
        .and_then(|entry| entry.pricing);

    Ok(match listed {
        Some(pricing) => (pricing, false),
        None => (capabilities::estimated_pricing(modality), true),
    })
}

fn cache_key(provider: AiProviderKind, endpoint: &ValidatedEndpoint) -> String {
    format!("ai.models.{}.{}", provider.as_str(), endpoint.canonical_url)
}

async fn fetch(provider: AiProviderKind, endpoint: &ValidatedEndpoint, key: &str) -> laravel::Result<Vec<ListedModel>> {
    let url = format!("{}/models", endpoint.canonical_url);
    let response = request(provider, &url, key).await?;
    if !response.successful() {
        return Err(laravel::Error::msg("model list refused"));
    }
    let body: Value = response.json()?;
    let today = today().await?;
    let field = if provider == AiProviderKind::Gemini {
        "models"
    } else {
        "data"
    };

    let mut models: Vec<ListedModel> = body[field]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|entry| offered(provider, entry))
        .filter(|model| model.retires_on.as_deref().is_none_or(|date| date > today.as_str()))
        .collect();
    models.sort_by(|a, b| a.model.cmp(&b.model));
    if models.is_empty() {
        return Err(laravel::Error::msg("empty model list"));
    }

    Ok(models)
}

/// One provider entry as the choices it gives: none, text, speech or both.
fn offered(provider: AiProviderKind, entry: &Value) -> Vec<ListedModel> {
    let id = match provider {
        AiProviderKind::Gemini => entry["name"].as_str().map(|name| name.trim_start_matches("models/")),
        _ => entry["id"].as_str(),
    };
    let Some(id) = id else {
        return Vec::new();
    };

    let modalities: &[AiModality] = match provider {
        AiProviderKind::Openai => openai_modalities(id),
        AiProviderKind::Anthropic if entry["lifecycle"] == "retired" => &[],
        AiProviderKind::Gemini if gemini_embeds(id, entry) => &[AiModality::Embedding],
        AiProviderKind::Gemini if gemini_generates_text(id, entry) => &[AiModality::Text, AiModality::Speech],
        AiProviderKind::Gemini | AiProviderKind::Elevenlabs => &[],
        AiProviderKind::Openrouter if openrouter_embeds(id, entry) => &[AiModality::Embedding],
        AiProviderKind::Ollama | AiProviderKind::OpenaiCompatible if looks_like_embedding_model(id) => {
            &[AiModality::Embedding]
        }
        _ => &[AiModality::Text],
    };

    let label = ["display_name", "displayName", "name"]
        .iter()
        .filter(|field| !(provider == AiProviderKind::Gemini && **field == "name"))
        .find_map(|field| entry[*field].as_str())
        .unwrap_or(id);
    let retires_on = ["shutdown_date", "retires_at", "expiration_date"]
        .iter()
        .find_map(|field| entry[*field].as_str())
        .and_then(|date| date.get(..10))
        .map(str::to_owned);

    modalities
        .iter()
        .map(|&modality| {
            let pricing = (provider == AiProviderKind::Openrouter)
                .then(|| openrouter_pricing(entry, modality))
                .flatten();

            ListedModel {
                modality,
                model: id.to_owned(),
                label: label.to_owned(),
                retires_on: retires_on.clone(),
                pricing,
            }
        })
        .collect()
}

/// OpenAI's list has no type field, so the name is all there is to go on.
fn openai_modalities(id: &str) -> &'static [AiModality] {
    let has = |parts: &[&str]| parts.iter().any(|part| id.contains(part));

    if has(&["realtime", "live"]) {
        return &[];
    }
    if has(&["transcribe", "whisper"]) {
        return &[AiModality::Speech];
    }
    if id.contains("embedding") {
        return if id.contains("ada") {
            &[]
        } else {
            &[AiModality::Embedding]
        };
    }

    let reasoning = id.starts_with('o') && id[1..].starts_with(|c: char| c.is_ascii_digit());
    let other_kind = has(&["audio", "tts", "image", "search", "embedding", "instruct", "moderation"]);

    if (id.starts_with("gpt-") || reasoning) && !other_kind {
        &[AiModality::Text]
    } else {
        &[]
    }
}

fn gemini_embeds(id: &str, entry: &Value) -> bool {
    let embeds = entry["supportedGenerationMethods"]
        .as_array()
        .is_some_and(|methods| methods.iter().any(|method| method == "embedContent"));

    embeds && id.contains("embedding")
}

fn openrouter_embeds(id: &str, entry: &Value) -> bool {
    let output_embeddings = entry["architecture"]["output_modalities"]
        .as_array()
        .is_some_and(|modalities| modalities.iter().any(|m| m == "embeddings"));

    output_embeddings || id.contains("embedding")
}

fn looks_like_embedding_model(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();

    ["embed", "bge-", "e5-", "gte-"].iter().any(|part| lower.contains(part))
}

fn gemini_generates_text(id: &str, entry: &Value) -> bool {
    let generates = entry["supportedGenerationMethods"]
        .as_array()
        .is_some_and(|methods| methods.iter().any(|method| method == "generateContent"));

    generates
        && id.starts_with("gemini")
        && !["tts", "image", "live", "embedding", "audio"]
            .iter()
            .any(|part| id.contains(part))
}

/// OpenRouter quotes dollars per token; a missing or negative figure means no fixed price.
fn openrouter_pricing(entry: &Value, modality: AiModality) -> Option<ModelPricing> {
    let scale = Decimal::from(1_000_000_000_000_u64);
    let zero = Decimal::from(0_u64);
    let per_million = |field: &str| {
        let dollars: Decimal = entry["pricing"][field].as_str()?.trim().parse().ok()?;
        if dollars < zero {
            return None;
        }
        let scaled = dollars * scale.clone();
        let truncated = scaled.to_i64()?;
        let micros = if scaled.is_integer() {
            truncated
        } else {
            truncated.checked_add(1)?
        };
        u64::try_from(micros).ok()
    };

    if modality == AiModality::Embedding {
        return Some(ModelPricing::EmbeddingTokens {
            input_micros_per_million: per_million("prompt")?,
        });
    }

    Some(ModelPricing::TextTokens {
        input_micros_per_million: per_million("prompt")?,
        output_micros_per_million: per_million("completion")?,
    })
}

async fn today() -> laravel::Result<String> {
    let date = laravel::now().in_tz("UTC")?.date();

    Ok(format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day()))
}
