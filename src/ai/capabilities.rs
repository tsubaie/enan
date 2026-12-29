use laravel::ai::Usage;
use serde::{Deserialize, Serialize};

use crate::models::{AiModality, AiProviderKind};

/// Fixed vector dimension shared by all pgvector embedding tables in Enan (#187).
pub const EMBEDDING_DIMENSIONS: u32 = 1024;

/// Whether this provider supports requesting Matryoshka dimension truncation (`dimensions: 1024`).
pub const fn supports_dimension_truncation(provider: AiProviderKind) -> bool {
    matches!(
        provider,
        AiProviderKind::Openai | AiProviderKind::Gemini | AiProviderKind::Openrouter
    )
}

/// Verified capability flags for a provider/model combination (ADR 0090).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ModelCapabilities {
    pub streaming: bool,
    pub structured_output: bool,
    pub tools: bool,
    pub transcription: bool,
    pub embeddings: bool,
    pub mixed_ar_en: bool,
    pub diarization: bool,
}

/// Pricing model in integer micro-dollars (1 USD = 1_000_000 micros) for atomic budget admission (AI-B04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModelPricing {
    /// Local / self-hosted endpoint with zero metered provider cost.
    LocalFree,
    /// Per-token text pricing in micro-dollars per 1,000,000 tokens.
    TextTokens {
        input_micros_per_million: u64,
        output_micros_per_million: u64,
    },
    /// Per-minute audio transcription pricing in micro-dollars per minute.
    AudioMinutes { micros_per_minute: u64 },
    /// Per-token embedding pricing in micro-dollars per 1,000,000 input tokens.
    EmbeddingTokens { input_micros_per_million: u64 },
}

/// Qualified model catalog entry exposed to Administration and used by admission checks.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct QualifiedModel {
    pub provider: AiProviderKind,
    pub modality: AiModality,
    pub model: &'static str,
    pub label: &'static str,
    pub qualified_on: &'static str,
    pub capabilities: ModelCapabilities,
    pub pricing: ModelPricing,
}

const TEXT_CAPABILITIES: ModelCapabilities = ModelCapabilities {
    streaming: true,
    structured_output: true,
    tools: true,
    transcription: false,
    embeddings: false,
    mixed_ar_en: false,
    diarization: false,
};

const SPEECH_CAPABILITIES: ModelCapabilities = ModelCapabilities {
    streaming: false,
    structured_output: false,
    tools: false,
    transcription: true,
    embeddings: false,
    mixed_ar_en: true,
    diarization: false,
};

const SPEECH_DIARIZE_CAPABILITIES: ModelCapabilities = ModelCapabilities {
    streaming: false,
    structured_output: false,
    tools: false,
    transcription: true,
    embeddings: false,
    mixed_ar_en: true,
    diarization: true,
};

const EMBEDDING_CAPABILITIES: ModelCapabilities = ModelCapabilities {
    streaming: false,
    structured_output: false,
    tools: false,
    transcription: false,
    embeddings: true,
    mixed_ar_en: true,
    diarization: false,
};

pub const QUALIFIED_MODELS: &[QualifiedModel] = &[
    QualifiedModel {
        provider: AiProviderKind::Openrouter,
        modality: AiModality::Text,
        model: "anthropic/claude-sonnet-4.6",
        label: "Claude Sonnet 4.6 (OpenRouter)",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 3_000_000,
            output_micros_per_million: 15_000_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openrouter,
        modality: AiModality::Text,
        model: "anthropic/claude-haiku-4.5",
        label: "Claude Haiku 4.5 (OpenRouter)",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 1_000_000,
            output_micros_per_million: 5_000_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openrouter,
        modality: AiModality::Text,
        model: "openai/gpt-4o-mini",
        label: "GPT-4o mini (OpenRouter)",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 150_000,
            output_micros_per_million: 600_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openrouter,
        modality: AiModality::Text,
        model: "google/gemini-2.5-flash",
        label: "Gemini 2.5 Flash (OpenRouter)",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 300_000,
            output_micros_per_million: 2_500_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openrouter,
        modality: AiModality::Text,
        model: "google/gemini-2.5-pro",
        label: "Gemini 2.5 Pro (OpenRouter)",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 1_250_000,
            output_micros_per_million: 10_000_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openrouter,
        modality: AiModality::Text,
        model: "openai/gpt-4o",
        label: "GPT-4o (OpenRouter)",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 2_500_000,
            output_micros_per_million: 10_000_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openai,
        modality: AiModality::Text,
        model: "gpt-4o-mini",
        label: "GPT-4o mini",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 150_000,
            output_micros_per_million: 600_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openai,
        modality: AiModality::Text,
        model: "gpt-4o",
        label: "GPT-4o",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 2_500_000,
            output_micros_per_million: 10_000_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openai,
        modality: AiModality::Text,
        model: "gpt-6-luna",
        label: "GPT-6 Luna",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 100_000,
            output_micros_per_million: 500_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openai,
        modality: AiModality::Speech,
        model: "gpt-transcribe",
        label: "GPT Transcribe",
        qualified_on: "2026-12-23",
        capabilities: SPEECH_CAPABILITIES,
        pricing: ModelPricing::AudioMinutes {
            micros_per_minute: 4_500,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openai,
        modality: AiModality::Speech,
        model: "gpt-4o-transcribe-diarize",
        label: "GPT-4o Transcribe (Speaker separation)",
        qualified_on: "2026-12-23",
        capabilities: SPEECH_DIARIZE_CAPABILITIES,
        pricing: ModelPricing::AudioMinutes {
            micros_per_minute: 6_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openai,
        modality: AiModality::Speech,
        model: "whisper-1",
        label: "Whisper v1",
        qualified_on: "2026-12-23",
        capabilities: SPEECH_CAPABILITIES,
        pricing: ModelPricing::AudioMinutes {
            micros_per_minute: 6_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Anthropic,
        modality: AiModality::Text,
        model: "claude-sonnet-4-6",
        label: "Claude Sonnet 4.6",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 3_000_000,
            output_micros_per_million: 15_000_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Anthropic,
        modality: AiModality::Text,
        model: "claude-haiku-4-5",
        label: "Claude Haiku 4.5",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 1_000_000,
            output_micros_per_million: 5_000_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Gemini,
        modality: AiModality::Text,
        model: "gemini-2.5-flash",
        label: "Gemini 2.5 Flash",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 300_000,
            output_micros_per_million: 2_500_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Gemini,
        modality: AiModality::Text,
        model: "gemini-2.5-pro",
        label: "Gemini 2.5 Pro",
        qualified_on: "2026-12-23",
        capabilities: TEXT_CAPABILITIES,
        pricing: ModelPricing::TextTokens {
            input_micros_per_million: 1_250_000,
            output_micros_per_million: 10_000_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Gemini,
        modality: AiModality::Speech,
        model: "gemini-2.5-flash",
        label: "Gemini 2.5 Flash (Speech)",
        qualified_on: "2026-12-23",
        capabilities: SPEECH_CAPABILITIES,
        pricing: ModelPricing::AudioMinutes {
            micros_per_minute: 2_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Elevenlabs,
        modality: AiModality::Speech,
        model: "scribe_v2",
        label: "ElevenLabs Scribe v2",
        qualified_on: "2026-12-23",
        capabilities: SPEECH_DIARIZE_CAPABILITIES,
        pricing: ModelPricing::AudioMinutes {
            micros_per_minute: 6_700,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openai,
        modality: AiModality::Embedding,
        model: "text-embedding-3-small",
        label: "Text Embedding 3 Small",
        qualified_on: "2026-12-24",
        capabilities: EMBEDDING_CAPABILITIES,
        pricing: ModelPricing::EmbeddingTokens {
            input_micros_per_million: 20_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openai,
        modality: AiModality::Embedding,
        model: "text-embedding-3-large",
        label: "Text Embedding 3 Large",
        qualified_on: "2026-12-24",
        capabilities: EMBEDDING_CAPABILITIES,
        pricing: ModelPricing::EmbeddingTokens {
            input_micros_per_million: 130_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Gemini,
        modality: AiModality::Embedding,
        model: "gemini-embedding-001",
        label: "Gemini Embedding 001",
        qualified_on: "2026-12-24",
        capabilities: EMBEDDING_CAPABILITIES,
        pricing: ModelPricing::EmbeddingTokens {
            input_micros_per_million: 150_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openrouter,
        modality: AiModality::Embedding,
        model: "openai/text-embedding-3-small",
        label: "Text Embedding 3 Small (OpenRouter)",
        qualified_on: "2026-12-24",
        capabilities: EMBEDDING_CAPABILITIES,
        pricing: ModelPricing::EmbeddingTokens {
            input_micros_per_million: 20_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openrouter,
        modality: AiModality::Embedding,
        model: "openai/text-embedding-3-large",
        label: "Text Embedding 3 Large (OpenRouter)",
        qualified_on: "2026-12-24",
        capabilities: EMBEDDING_CAPABILITIES,
        pricing: ModelPricing::EmbeddingTokens {
            input_micros_per_million: 130_000,
        },
    },
    QualifiedModel {
        provider: AiProviderKind::Openrouter,
        modality: AiModality::Embedding,
        model: "google/gemini-embedding-001",
        label: "Gemini Embedding 001 (OpenRouter)",
        qualified_on: "2026-12-24",
        capabilities: EMBEDDING_CAPABILITIES,
        pricing: ModelPricing::EmbeddingTokens {
            input_micros_per_million: 150_000,
        },
    },
];

/// Look up a qualified catalog entry for `(provider, modality, model)`.
pub fn find_qualified(provider: AiProviderKind, modality: AiModality, model: &str) -> Option<&'static QualifiedModel> {
    QUALIFIED_MODELS
        .iter()
        .find(|entry| entry.provider == provider && entry.modality == modality && entry.model == model)
}

/// AI-B11: a model Administration offers first. A price here is the provider's published one.
#[derive(Debug, Clone, Copy)]
pub struct Recommendation {
    pub provider: AiProviderKind,
    pub modality: AiModality,
    pub model: &'static str,
    pub label: &'static str,
    pub capabilities: ModelCapabilities,
    pub pricing: Option<ModelPricing>,
}

const fn suggest(
    provider: AiProviderKind,
    modality: AiModality,
    model: &'static str,
    label: &'static str,
    capabilities: ModelCapabilities,
    pricing: Option<ModelPricing>,
) -> Recommendation {
    Recommendation {
        provider,
        modality,
        model,
        label,
        capabilities,
        pricing,
    }
}

/// Balanced choice first: it is what a newly chosen provider starts on. Published prices checked 2026-12-23;
/// Haiku uses its long-prompt tier.
pub const RECOMMENDED: &[Recommendation] = &[
    suggest(
        AiProviderKind::Openrouter,
        AiModality::Text,
        "~anthropic/claude-sonnet-latest",
        "Claude Sonnet (latest)",
        TEXT_CAPABILITIES,
        None,
    ),
    suggest(
        AiProviderKind::Openrouter,
        AiModality::Text,
        "~openai/gpt-terra-latest",
        "GPT Terra (latest)",
        TEXT_CAPABILITIES,
        None,
    ),
    suggest(
        AiProviderKind::Openrouter,
        AiModality::Text,
        "~google/gemini-flash-latest",
        "Gemini Flash (latest)",
        TEXT_CAPABILITIES,
        None,
    ),
    suggest(
        AiProviderKind::Openai,
        AiModality::Text,
        "gpt-6.1-terra",
        "GPT-6.1 Terra",
        TEXT_CAPABILITIES,
        Some(ModelPricing::TextTokens {
            input_micros_per_million: 1_000_000,
            output_micros_per_million: 5_000_000,
        }),
    ),
    suggest(
        AiProviderKind::Openai,
        AiModality::Text,
        "gpt-6-luna",
        "GPT-6 Luna",
        TEXT_CAPABILITIES,
        Some(ModelPricing::TextTokens {
            input_micros_per_million: 100_000,
            output_micros_per_million: 500_000,
        }),
    ),
    suggest(
        AiProviderKind::Openai,
        AiModality::Text,
        "gpt-6.2-sol",
        "GPT-6.2 Sol",
        TEXT_CAPABILITIES,
        Some(ModelPricing::TextTokens {
            input_micros_per_million: 2_000_000,
            output_micros_per_million: 10_000_000,
        }),
    ),
    suggest(
        AiProviderKind::Openai,
        AiModality::Speech,
        "gpt-transcribe",
        "GPT Transcribe",
        SPEECH_CAPABILITIES,
        None,
    ),
    suggest(
        AiProviderKind::Openai,
        AiModality::Speech,
        "gpt-4o-transcribe-diarize",
        "GPT-4o Transcribe (Speaker separation)",
        SPEECH_DIARIZE_CAPABILITIES,
        None,
    ),
    suggest(
        AiProviderKind::Anthropic,
        AiModality::Text,
        "claude-sonnet-5-6",
        "Claude Sonnet 5.6",
        TEXT_CAPABILITIES,
        Some(ModelPricing::TextTokens {
            input_micros_per_million: 2_000_000,
            output_micros_per_million: 10_000_000,
        }),
    ),
    suggest(
        AiProviderKind::Anthropic,
        AiModality::Text,
        "claude-haiku-5-5",
        "Claude Haiku 5.5",
        TEXT_CAPABILITIES,
        Some(ModelPricing::TextTokens {
            input_micros_per_million: 500_000,
            output_micros_per_million: 2_500_000,
        }),
    ),
    suggest(
        AiProviderKind::Anthropic,
        AiModality::Text,
        "claude-opus-5-6",
        "Claude Opus 5.6",
        TEXT_CAPABILITIES,
        Some(ModelPricing::TextTokens {
            input_micros_per_million: 4_000_000,
            output_micros_per_million: 20_000_000,
        }),
    ),
    suggest(
        AiProviderKind::Gemini,
        AiModality::Text,
        "gemini-flash-latest",
        "Gemini Flash (latest)",
        TEXT_CAPABILITIES,
        None,
    ),
    suggest(
        AiProviderKind::Gemini,
        AiModality::Speech,
        "gemini-flash-latest",
        "Gemini Flash (latest)",
        SPEECH_CAPABILITIES,
        None,
    ),
    suggest(
        AiProviderKind::Elevenlabs,
        AiModality::Speech,
        "scribe_v2",
        "Scribe v2",
        SPEECH_DIARIZE_CAPABILITIES,
        None,
    ),
    suggest(
        AiProviderKind::Openai,
        AiModality::Embedding,
        "text-embedding-3-small",
        "Text Embedding 3 Small",
        EMBEDDING_CAPABILITIES,
        None,
    ),
    suggest(
        AiProviderKind::Gemini,
        AiModality::Embedding,
        "gemini-embedding-001",
        "Gemini Embedding 001",
        EMBEDDING_CAPABILITIES,
        None,
    ),
    suggest(
        AiProviderKind::Openrouter,
        AiModality::Embedding,
        "openai/text-embedding-3-small",
        "Text Embedding 3 Small (OpenRouter)",
        EMBEDDING_CAPABILITIES,
        None,
    ),
];

/// The position and entry of a recommended model.
pub fn recommendation(
    provider: AiProviderKind,
    modality: AiModality,
    model: &str,
) -> Option<(usize, &'static Recommendation)> {
    RECOMMENDED
        .iter()
        .enumerate()
        .find(|(_, entry)| entry.provider == provider && entry.modality == modality && entry.model == model)
}

/// The verified price of a target, when we have one.
pub fn known_pricing(
    provider: AiProviderKind,
    modality: AiModality,
    model: &str,
    is_local: bool,
) -> Option<ModelPricing> {
    if is_local {
        return Some(ModelPricing::LocalFree);
    }

    find_qualified(provider, modality, model)
        .map(|entry| entry.pricing)
        .or_else(|| recommendation(provider, modality, model).and_then(|(_, entry)| entry.pricing))
}

/// AI-B04: a deliberately high price for a paid model without a verified one, so the cap still holds.
pub const fn estimated_pricing(modality: AiModality) -> ModelPricing {
    match modality {
        AiModality::Text => ModelPricing::TextTokens {
            input_micros_per_million: 30_000_000,
            output_micros_per_million: 180_000_000,
        },
        AiModality::Speech => ModelPricing::AudioMinutes {
            micros_per_minute: 100_000,
        },
        AiModality::Embedding => ModelPricing::EmbeddingTokens {
            input_micros_per_million: 1_000_000,
        },
    }
}

/// Resolve capability flags for a target. Unqualified models only expose conservative baseline flags.
pub fn capabilities_for(provider: AiProviderKind, modality: AiModality, model: &str) -> ModelCapabilities {
    if let Some(entry) = find_qualified(provider, modality, model) {
        return entry.capabilities;
    }
    if let Some((_, entry)) = recommendation(provider, modality, model) {
        return entry.capabilities;
    }

    match (provider, modality) {
        (AiProviderKind::Ollama | AiProviderKind::OpenaiCompatible, AiModality::Text) => ModelCapabilities {
            streaming: true,
            structured_output: true,
            tools: false,
            transcription: false,
            embeddings: false,
            mixed_ar_en: false,
            diarization: false,
        },
        (AiProviderKind::OpenaiCompatible, AiModality::Speech) => ModelCapabilities {
            streaming: false,
            structured_output: false,
            tools: false,
            transcription: true,
            embeddings: false,
            mixed_ar_en: false,
            diarization: false,
        },
        (AiProviderKind::Ollama | AiProviderKind::OpenaiCompatible, AiModality::Embedding) => ModelCapabilities {
            streaming: false,
            structured_output: false,
            tools: false,
            transcription: false,
            embeddings: true,
            mixed_ar_en: false,
            diarization: false,
        },
        _ => ModelCapabilities {
            streaming: false,
            structured_output: false,
            tools: false,
            transcription: false,
            embeddings: false,
            mixed_ar_en: false,
            diarization: false,
        },
    }
}

/// Compute exact integer micro-dollar cost for a text call (ceiling-rounded so paid tokens never round to zero).
pub fn text_cost_micros(pricing: ModelPricing, input_tokens: u64, output_tokens: u64) -> Option<u64> {
    match pricing {
        ModelPricing::LocalFree => Some(0),
        ModelPricing::TextTokens {
            input_micros_per_million,
            output_micros_per_million,
        } => {
            let input_cost = u128::from(input_tokens)
                .saturating_mul(u128::from(input_micros_per_million))
                .div_ceil(1_000_000);
            let output_cost = u128::from(output_tokens)
                .saturating_mul(u128::from(output_micros_per_million))
                .div_ceil(1_000_000);

            u64::try_from(input_cost.saturating_add(output_cost)).ok()
        }
        ModelPricing::AudioMinutes { .. } | ModelPricing::EmbeddingTokens { .. } => None,
    }
}

/// AI-B04: what a chat reply cost. Saving part of a request to the provider's cache costs a quarter more than sending
/// it. Reading it back costs far less, by a share that differs per model, so it is counted in full and errs high.
pub fn reply_cost_micros(pricing: ModelPricing, usage: &Usage) -> Option<u64> {
    let surcharge = usage.cache_write_input_tokens.unwrap_or(0).div_ceil(4);

    text_cost_micros(
        pricing,
        usage.input_tokens.saturating_add(surcharge),
        usage.output_tokens,
    )
}

/// Compute exact integer micro-dollar cost for an audio transcription call (ceiling-rounded).
pub fn audio_cost_micros(pricing: ModelPricing, audio_seconds: u64) -> Option<u64> {
    match pricing {
        ModelPricing::LocalFree => Some(0),
        ModelPricing::AudioMinutes { micros_per_minute } => {
            let cost = u128::from(audio_seconds)
                .saturating_mul(u128::from(micros_per_minute))
                .div_ceil(60);

            u64::try_from(cost).ok()
        }
        ModelPricing::TextTokens { .. } | ModelPricing::EmbeddingTokens { .. } => None,
    }
}

/// Compute exact integer micro-dollar cost for an embedding call (ceiling-rounded).
pub fn embedding_cost_micros(pricing: ModelPricing, input_tokens: u64) -> Option<u64> {
    match pricing {
        ModelPricing::LocalFree => Some(0),
        ModelPricing::EmbeddingTokens {
            input_micros_per_million,
        } => {
            let cost = u128::from(input_tokens)
                .saturating_mul(u128::from(input_micros_per_million))
                .div_ceil(1_000_000);

            u64::try_from(cost).ok()
        }
        ModelPricing::TextTokens { .. } | ModelPricing::AudioMinutes { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_b04_saving_to_the_cache_costs_a_quarter_more_and_reading_it_back_is_not_discounted() {
        let pricing = ModelPricing::TextTokens {
            input_micros_per_million: 2_000_000,
            output_micros_per_million: 10_000_000,
        };
        let usage = |saved, read| Usage {
            input_tokens: 10_000,
            output_tokens: 100,
            cache_write_input_tokens: saved,
            cache_read_input_tokens: read,
            ..Usage::default()
        };

        assert_eq!(reply_cost_micros(pricing, &usage(None, None)), Some(21_000));
        assert_eq!(reply_cost_micros(pricing, &usage(Some(8_000), None)), Some(25_000));
        assert_eq!(reply_cost_micros(pricing, &usage(None, Some(8_000))), Some(21_000));
    }
}
