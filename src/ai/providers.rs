use std::str::FromStr;

use laravel::ai::{self, Attachment, ProviderTarget};
use laravel::config::ai::{Anthropic, ElevenLabs, Gemini, OpenAi, OpenAiCompatible};
use laravel::http::client;
use laravel::prelude::*;

use crate::actions::settings;
use crate::ai::budget::{self, ReservationRequest, Settlement};
use crate::ai::capabilities::{self, ModelPricing};
use crate::ai::egress::{self, EgressBlockedError, ValidatedEndpoint};
use crate::ai::model_list;
use crate::models::{AiConnection, AiModality, AiProviderKind, AiSettings, AiSlot, User};

/// Half a second of silent 8kHz mono 8-bit PCM WAV for synthetic speech connection tests.
/// Providers reject clips shorter than 0.1 second.
const SILENT_WAV: &[u8] = &{
    let mut wav = [0x80_u8; 4044];
    let header = *b"RIFF\xc4\x0f\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\xa0\x0f\0\0";
    let mut i = 0;
    while i < header.len() {
        wav[i] = header[i];
        i += 1;
    }
    wav
};

/// A single policy-checked runtime target ready for one AI attempt (AI-B02, AI-B03).
/// Constructed strictly from the encrypted `ai_providers` in the database — never from `.env` API keys.
#[derive(Debug, Clone)]
pub struct ResolvedAttempt {
    pub slot: AiSlot,
    pub provider: AiProviderKind,
    pub model: String,
    pub endpoint: ValidatedEndpoint,
    pub pricing: ModelPricing,
    pub target: ProviderTarget,
}

/// Live workspace AI policy checked before every attempt (AI-B01, AI-B03).
#[derive(Debug, Clone, Copy)]
pub struct LivePolicy {
    pub enabled: bool,
    pub local_only: bool,
    pub failover_enabled: bool,
}

/// Why an attempt cannot proceed before contacting a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyRefusal {
    Disabled,
    ActorInactive,
    ActorNotAllowed,
    NotConfigured,
    CredentialsUnreadable,
    MissingApiKey,
    DestinationBlocked(&'static str),
    DestinationChanged,
}

impl PolicyRefusal {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Disabled => "ai_disabled",
            Self::ActorInactive => "actor_inactive",
            Self::ActorNotAllowed => "actor_not_allowed",
            Self::NotConfigured => "not_configured",
            Self::CredentialsUnreadable => "credentials",
            Self::MissingApiKey => "missing_api_key",
            Self::DestinationBlocked(reason) => reason,
            Self::DestinationChanged => "destination_changed",
        }
    }
}

/// Read the live workspace AI switches from settings.
pub async fn live_policy() -> laravel::Result<LivePolicy> {
    Ok(LivePolicy {
        enabled: settings::get("ai.enabled").await?.as_bool().unwrap_or(false),
        local_only: settings::get("ai.local_only").await?.as_bool().unwrap_or(false),
        failover_enabled: settings::get("ai.failover_enabled").await?.as_bool().unwrap_or(false),
    })
}

/// AI-B14: whether this member may use AI while it is on. Administrators always may.
pub async fn allows(user: &User) -> laravel::Result<bool> {
    if user.is_admin() {
        return Ok(true);
    }

    let access = settings::text("ai.access").await?;
    let members = if access == "selected" {
        Some(settings::get("ai.access_members").await?)
    } else {
        None
    };

    Ok(allows_from(user, Some(access.as_str()), members.as_ref()))
}

/// Evaluate AI-B14 access from already-fetched workspace settings (avoiding extra per-request queries).
pub fn allows_from(user: &User, access: Option<&str>, access_members: Option<&serde_json::Value>) -> bool {
    if user.is_admin() {
        return true;
    }

    match access.unwrap_or("everyone") {
        "everyone" => true,
        "selected" => {
            let id = user.id.to_string();
            access_members
                .and_then(serde_json::Value::as_array)
                .is_some_and(|members| members.iter().any(|member| member.as_str() == Some(&id)))
        }
        _ => false,
    }
}

pub async fn load_slot(slot: AiSlot) -> laravel::Result<Option<AiSettings>> {
    AiSettings::query()
        .filter(AiSettings::slot.eq(slot.as_str()))
        .first()
        .await
}

/// Load all connected providers in one query, falling back to per-provider isolation if any row
/// cannot be decrypted after `APP_KEY` rotation (ADMIN-B60 / AI-B02).
pub async fn load_all_connections() -> laravel::Result<Vec<(AiProviderKind, Option<AiConnection>)>> {
    match AiConnection::query().get().await {
        Ok(rows) => Ok(AiProviderKind::ALL
            .into_iter()
            .filter_map(|provider| {
                rows.iter()
                    .find(|row| row.provider == provider.as_str())
                    .cloned()
                    .map(|row| (provider, Some(row)))
            })
            .collect()),
        Err(_) => {
            let mut loaded = Vec::new();
            for provider in AiProviderKind::ALL {
                if let Some(saved) = load_connection(provider).await? {
                    loaded.push((provider, saved));
                }
            }
            Ok(loaded)
        }
    }
}

/// Load a provider's connection, distinguishing "missing" (`None`) from "present but undecryptable after
/// `APP_KEY` rotation" (`Some(None)`), matching `MailSettings` resilience (ADMIN-B60 / AI-B02).
pub async fn load_connection(provider: AiProviderKind) -> laravel::Result<Option<Option<AiConnection>>> {
    let name = provider.as_str();
    match AiConnection::query()
        .filter(AiConnection::provider.eq(name))
        .first()
        .await
    {
        Ok(saved) => Ok(saved.map(Some)),
        Err(_)
            if AiConnection::query()
                .filter(AiConnection::provider.eq(name))
                .exists()
                .await? =>
        {
            Ok(Some(None))
        }
        Err(error) => Err(error),
    }
}

/// Build an eligible, policy-verified runtime `ProviderTarget` for one slot.
/// Rechecks endpoint egress and `local_only` rules live. Never reads API keys from `.env`.
pub async fn resolve_slot(slot: AiSlot, local_only: bool) -> laravel::Result<Result<ResolvedAttempt, PolicyRefusal>> {
    let Some(saved) = load_slot(slot).await? else {
        return Ok(Err(PolicyRefusal::NotConfigured));
    };

    let Ok(provider) = AiProviderKind::from_str(&saved.provider) else {
        return Ok(Err(PolicyRefusal::NotConfigured));
    };

    if !provider.supports_modality(slot.modality()) {
        return Ok(Err(PolicyRefusal::NotConfigured));
    }

    let connection = match load_connection(provider).await? {
        Some(Some(connection)) => connection,
        Some(None) => return Ok(Err(PolicyRefusal::CredentialsUnreadable)),
        None => return Ok(Err(PolicyRefusal::NotConfigured)),
    };

    let endpoint = match egress::validate_endpoint(provider, connection.base_url.as_deref(), local_only) {
        Ok(endpoint) => endpoint,
        Err(error) => return Ok(Err(PolicyRefusal::DestinationBlocked(error.code()))),
    };

    let api_key = connection
        .api_key
        .map(|sealed| sealed.into_inner())
        .filter(|key| !key.is_empty());

    if provider.requires_api_key() && api_key.is_none() {
        return Ok(Err(PolicyRefusal::MissingApiKey));
    }

    let target = build_runtime_target(provider, slot.modality(), &saved.model, &endpoint, api_key.as_deref());
    let (pricing, _) =
        model_list::price(provider, slot.modality(), &saved.model, &endpoint, api_key.as_deref()).await?;

    Ok(Ok(ResolvedAttempt {
        slot,
        provider,
        model: saved.model,
        endpoint,
        pricing,
        target,
    }))
}

/// Plan ordered attempts for a modality (`[primary]` or `[primary, fallback]` when `failover_enabled` is true).
///
/// AI-B03:
/// - Checks live `ai.enabled` and active membership for `actor` (if supplied).
/// - If `approved_destination` is supplied (e.g., queued voice capture), refuses if the resolved destination
///   changed to a different external destination so renewed consent is required.
/// - Under `local_only`, any external primary or external fallback is strictly excluded so a local primary
///   failure can NEVER leak data to an external fallback.
pub async fn plan_attempts(
    modality: AiModality,
    actor: Option<&User>,
    approved_destination: Option<&str>,
) -> laravel::Result<Result<Vec<ResolvedAttempt>, PolicyRefusal>> {
    let policy = live_policy().await?;
    if !policy.enabled {
        return Ok(Err(PolicyRefusal::Disabled));
    }

    if let Some(actor) = actor {
        // Read again: the role, the membership or the access list may have changed since the request.
        let Some(actor) = User::query()
            .filter(User::id.eq(actor.id) & User::is_active.eq(true))
            .first()
            .await?
        else {
            return Ok(Err(PolicyRefusal::ActorInactive));
        };
        if !allows(&actor).await? {
            return Ok(Err(PolicyRefusal::ActorNotAllowed));
        }
    }

    let (primary_slot, fallback_slot) = match modality {
        AiModality::Text => (AiSlot::TextPrimary, Some(AiSlot::TextFallback)),
        AiModality::Speech => (AiSlot::SpeechPrimary, Some(AiSlot::SpeechFallback)),
        AiModality::Embedding => (AiSlot::EmbeddingPrimary, None),
    };

    let mut attempts = Vec::new();
    let mut primary_err = None;

    match resolve_slot(primary_slot, policy.local_only).await? {
        Ok(attempt) => {
            if let Some(expected) = approved_destination
                && !attempt.endpoint.is_local
                && attempt.endpoint.canonical_url != expected
            {
                return Ok(Err(PolicyRefusal::DestinationChanged));
            }
            attempts.push(attempt);
        }
        Err(reason) => primary_err = Some(reason),
    }

    if policy.failover_enabled
        && let Some(fallback_slot) = fallback_slot
        && let Ok(fallback) = resolve_slot(fallback_slot, policy.local_only).await?
    {
        let consent_ok = approved_destination
            .is_none_or(|expected| fallback.endpoint.is_local || fallback.endpoint.canonical_url == expected);
        if consent_ok {
            attempts.push(fallback);
        }
    }

    if attempts.is_empty() {
        return Ok(Err(primary_err.unwrap_or(PolicyRefusal::NotConfigured)));
    }

    Ok(Ok(attempts))
}

fn build_runtime_target(
    provider: AiProviderKind,
    modality: AiModality,
    model: &str,
    endpoint: &ValidatedEndpoint,
    api_key: Option<&str>,
) -> ProviderTarget {
    let key = api_key.unwrap_or_default();

    match provider {
        AiProviderKind::Openrouter => {
            let mut cfg = OpenAiCompatible::new(&endpoint.canonical_url).api_key(key);
            cfg = match modality {
                AiModality::Embedding => cfg.embedding_model(model),
                _ => cfg.default_model(model),
            };
            ProviderTarget::from(cfg)
        }
        AiProviderKind::Openai => {
            let mut cfg = OpenAi::with_api_key(key).base_url(&endpoint.canonical_url);
            cfg = match modality {
                AiModality::Text => cfg.default_model(model),
                AiModality::Speech => cfg.transcription_model(model),
                AiModality::Embedding => cfg.embedding_model(model),
            };
            ProviderTarget::from(cfg)
        }
        AiProviderKind::Anthropic => ProviderTarget::from(
            Anthropic::with_api_key(key)
                .base_url(&endpoint.canonical_url)
                .default_model(model),
        ),
        AiProviderKind::Gemini => {
            let mut cfg = Gemini::with_api_key(key).base_url(&endpoint.canonical_url);
            cfg = match modality {
                AiModality::Text => cfg.default_model(model),
                AiModality::Speech => cfg.transcription_model(model),
                AiModality::Embedding => cfg.embedding_model(model),
            };
            ProviderTarget::from(cfg)
        }
        AiProviderKind::Elevenlabs => ProviderTarget::from(
            ElevenLabs::with_api_key(key)
                .base_url(&endpoint.canonical_url)
                .transcription_model(model),
        ),
        AiProviderKind::Ollama | AiProviderKind::OpenaiCompatible => {
            let mut cfg = OpenAiCompatible::new(&endpoint.canonical_url);
            if !key.is_empty() {
                cfg = cfg.api_key(key);
            }
            cfg = match modality {
                AiModality::Text => cfg.default_model(model),
                AiModality::Speech => cfg.transcription_model(model),
                AiModality::Embedding => cfg.embedding_model(model),
            };
            ProviderTarget::from(cfg)
        }
    }
}

/// Outcome of an administrator's explicit synthetic connection test.
#[derive(Debug, Clone)]
pub struct ConnectionTestOutcome {
    pub provider: AiProviderKind,
    pub model: String,
    pub destination_label: String,
    pub actual_micros: u64,
}

/// Run an explicit administrator connection test for a slot using synthetic input.
///
/// Works even while `ai.enabled = false` (AI-B01), enforces egress + `local_only` rules (AI-B02/B03),
/// and reserves + settles budget via `ai_runs` BEFORE making the outbound provider call (AI-B04).
pub async fn run_connection_test(
    actor: &User,
    slot: AiSlot,
) -> laravel::Result<Result<ConnectionTestOutcome, &'static str>> {
    let policy = live_policy().await?;
    let attempt = match resolve_slot(slot, policy.local_only).await? {
        Ok(attempt) => attempt,
        Err(refusal) => return Ok(Err(refusal.code())),
    };

    // Bounded worst-case cost for a tiny synthetic connection test (<= 64 input / 16 output tokens, or 5s audio).
    let max_cost_micros = match slot.modality() {
        AiModality::Text => capabilities::text_cost_micros(attempt.pricing, 64, 16),
        AiModality::Speech => capabilities::audio_cost_micros(attempt.pricing, 5),
        AiModality::Embedding => capabilities::embedding_cost_micros(attempt.pricing, 64),
    };

    let reservation = match budget::reserve(ReservationRequest {
        actor_id: Some(actor.id),
        capability: "connection_test".to_owned(),
        source_type: Some("admin_test".to_owned()),
        source_id: None,
        source_revision: None,
        generation: 1,
        provider: attempt.provider.as_str().to_owned(),
        model: attempt.model.clone(),
        destination_kind: attempt.endpoint.destination_kind().to_owned(),
        destination_label: attempt.endpoint.destination_label.clone(),
        max_cost_micros,
    })
    .await?
    {
        Ok(reservation) => reservation,
        Err(refusal) => return Ok(Err(refusal.code())),
    };

    let call_result = match slot.modality() {
        AiModality::Text => ai::prompt("Reply with OK.")
            .provider(attempt.target)
            .model(attempt.model.as_str())
            .max_tokens(16)
            .timeout(15.seconds())
            .await
            .map(|response| {
                let input_tokens = response.usage.input_tokens;
                let output_tokens = response.usage.output_tokens;
                let actual_micros =
                    capabilities::text_cost_micros(attempt.pricing, input_tokens, output_tokens).unwrap_or(0);
                (actual_micros, input_tokens, output_tokens, 0_u32)
            }),
        AiModality::Speech => ai::transcribe(Attachment::from_bytes(SILENT_WAV, "audio/wav"))
            .provider(attempt.target)
            .model(attempt.model.as_str())
            .timeout(15.seconds())
            .await
            .map(|response| {
                let seconds = response
                    .usage
                    .audio_seconds
                    .map(|d| d.ceil().max(1.0) as u32)
                    .unwrap_or(1);
                let actual_micros = capabilities::audio_cost_micros(attempt.pricing, u64::from(seconds)).unwrap_or(0);
                (actual_micros, 0_u64, 0_u64, seconds)
            }),
        AiModality::Embedding => {
            let mut req = ai::embed("Enan embedding connection test.")
                .provider(attempt.target)
                .model(attempt.model.as_str())
                .for_document()
                .without_cache()
                .timeout(15.seconds());
            if capabilities::supports_dimension_truncation(attempt.provider) {
                req = req.dimensions(capabilities::EMBEDDING_DIMENSIONS);
            }
            match req.await {
                Ok(response) => {
                    let input_tokens = response.usage.input_tokens;
                    let actual_micros = capabilities::embedding_cost_micros(attempt.pricing, input_tokens).unwrap_or(0);
                    if response.embedding.len() == capabilities::EMBEDDING_DIMENSIONS as usize {
                        Ok((actual_micros, input_tokens, 0_u64, 0_u32))
                    } else {
                        budget::settle(
                            reservation.run_id,
                            Settlement::Failed {
                                actual_micros,
                                input_tokens,
                                output_tokens: 0,
                                audio_seconds: 0,
                                attempts: 1,
                                error_code: "dimension_mismatch",
                            },
                        )
                        .await?;
                        tracing::warn!(
                            slot = slot.as_str(),
                            provider = attempt.provider.as_str(),
                            got = response.embedding.len(),
                            expected = capabilities::EMBEDDING_DIMENSIONS,
                            "AI embedding connection test returned unsupported dimensions"
                        );
                        return Ok(Err("dimension_mismatch"));
                    }
                }
                Err(error) => Err(error),
            }
        }
    };

    match call_result {
        Ok((actual_micros, input_tokens, output_tokens, audio_seconds)) => {
            budget::settle(
                reservation.run_id,
                Settlement::Completed {
                    actual_micros,
                    input_tokens,
                    output_tokens,
                    audio_seconds,
                    attempts: 1,
                },
            )
            .await?;

            Ok(Ok(ConnectionTestOutcome {
                provider: attempt.provider,
                model: attempt.model,
                destination_label: attempt.endpoint.destination_label,
                actual_micros,
            }))
        }
        Err(error) => {
            let reason = classify_provider_error(&error);
            if reason == "timeout" {
                budget::settle(
                    reservation.run_id,
                    Settlement::Uncertain {
                        held_micros: reservation.reserved_micros,
                        attempts: 1,
                        error_code: reason,
                    },
                )
                .await?;
            } else {
                budget::settle(
                    reservation.run_id,
                    Settlement::Failed {
                        actual_micros: 0,
                        input_tokens: 0,
                        output_tokens: 0,
                        audio_seconds: 0,
                        attempts: 1,
                        error_code: reason,
                    },
                )
                .await?;
            }

            // AI-B10: log only opaque metadata and safe error classification, never raw upstream bodies or secrets.
            tracing::warn!(
                slot = slot.as_str(),
                provider = attempt.provider.as_str(),
                reason,
                "AI connection test failed"
            );

            Ok(Err(reason))
        }
    }
}

/// Map any provider/client error to a short, safe error code without ever exposing raw upstream bodies or keys.
pub fn classify_provider_error(error: &laravel::Error) -> &'static str {
    if let Some(provider_err) = error.downcast_ref::<ai::ProviderError>() {
        return classify_status(provider_err.status);
    }

    if error.downcast_ref::<ai::RateLimited>().is_some() {
        return "rate_limited";
    }
    if error.downcast_ref::<ai::InsufficientCredits>().is_some() {
        return "insufficient_credits";
    }
    if error.downcast_ref::<ai::Overloaded>().is_some() {
        return "provider_unavailable";
    }

    if let Some(client_err) = error.downcast_ref::<client::Error>() {
        if let Some(blocked) = find_egress_blocked(client_err) {
            return blocked.0.code();
        }
        if client_err.is_timeout() {
            return "timeout";
        }
        if let Some(response) = client_err.response() {
            return classify_status(Some(response.status().as_u16()));
        }
        return "network";
    }

    "network"
}

fn find_egress_blocked<'a>(error: &'a (dyn std::error::Error + 'static)) -> Option<&'a EgressBlockedError> {
    let mut current: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(err) = current {
        if let Some(blocked) = err.downcast_ref::<EgressBlockedError>() {
            return Some(blocked);
        }
        current = err.source();
    }
    None
}

pub(crate) const fn classify_status(status: Option<u16>) -> &'static str {
    match status {
        Some(300..=399) => "redirect_refused",
        Some(401 | 403) => "auth",
        Some(404) => "model_not_found",
        Some(429) => "rate_limited",
        Some(500..=599) => "provider_unavailable",
        _ => "provider_error",
    }
}
