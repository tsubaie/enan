use std::str::FromStr;

use laravel::auth::policy;
use laravel::crypt::Encrypted;
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

/// Independent provider configuration slots for text, speech, and embeddings (AI-B02, AI-B03, AI-B15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiSlot {
    TextPrimary,
    TextFallback,
    SpeechPrimary,
    SpeechFallback,
    EmbeddingPrimary,
}

impl AiSlot {
    pub const ALL: [Self; 5] = [
        Self::TextPrimary,
        Self::TextFallback,
        Self::SpeechPrimary,
        Self::SpeechFallback,
        Self::EmbeddingPrimary,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TextPrimary => "text_primary",
            Self::TextFallback => "text_fallback",
            Self::SpeechPrimary => "speech_primary",
            Self::SpeechFallback => "speech_fallback",
            Self::EmbeddingPrimary => "embedding_primary",
        }
    }

    pub const fn modality(self) -> AiModality {
        match self {
            Self::TextPrimary | Self::TextFallback => AiModality::Text,
            Self::SpeechPrimary | Self::SpeechFallback => AiModality::Speech,
            Self::EmbeddingPrimary => AiModality::Embedding,
        }
    }

    pub const fn is_fallback(self) -> bool {
        matches!(self, Self::TextFallback | Self::SpeechFallback)
    }
}

impl FromStr for AiSlot {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "text_primary" => Ok(Self::TextPrimary),
            "text_fallback" => Ok(Self::TextFallback),
            "speech_primary" => Ok(Self::SpeechPrimary),
            "speech_fallback" => Ok(Self::SpeechFallback),
            "embedding_primary" => Ok(Self::EmbeddingPrimary),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiModality {
    Text,
    Speech,
    Embedding,
}

/// Runtime AI provider drivers supported by Enan (ADR 0090). OpenRouter is listed first as the primary gateway.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiProviderKind {
    Openrouter,
    Openai,
    Anthropic,
    Gemini,
    Elevenlabs,
    Ollama,
    OpenaiCompatible,
}

impl AiProviderKind {
    pub const ALL: [Self; 7] = [
        Self::Openrouter,
        Self::Openai,
        Self::Anthropic,
        Self::Gemini,
        Self::Elevenlabs,
        Self::Ollama,
        Self::OpenaiCompatible,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Openrouter => "openrouter",
            Self::Openai => "openai",
            Self::Anthropic => "anthropic",
            Self::Gemini => "gemini",
            Self::Elevenlabs => "elevenlabs",
            Self::Ollama => "ollama",
            Self::OpenaiCompatible => "openai_compatible",
        }
    }

    pub const fn requires_api_key(self) -> bool {
        matches!(
            self,
            Self::Openrouter | Self::Openai | Self::Anthropic | Self::Gemini | Self::Elevenlabs
        )
    }

    pub const fn requires_base_url(self) -> bool {
        matches!(self, Self::Ollama | Self::OpenaiCompatible)
    }

    pub const fn supports_modality(self, modality: AiModality) -> bool {
        match (self, modality) {
            (Self::Openai | Self::Gemini | Self::OpenaiCompatible, _) => true,
            (Self::Openrouter | Self::Ollama, AiModality::Text | AiModality::Embedding) => true,
            (Self::Anthropic, AiModality::Text) => true,
            (Self::Elevenlabs, AiModality::Speech) => true,
            (Self::Openrouter | Self::Anthropic | Self::Ollama, AiModality::Speech)
            | (Self::Anthropic | Self::Elevenlabs, AiModality::Embedding)
            | (Self::Elevenlabs, AiModality::Text) => false,
        }
    }

    /// Canonical default base URL matching each provider's API version path expected by `laravel-rust` 0.5.
    pub const fn default_base_url(self) -> Option<&'static str> {
        match self {
            Self::Openrouter => Some("https://openrouter.ai/api/v1"),
            Self::Openai => Some("https://api.openai.com/v1"),
            Self::Anthropic => Some("https://api.anthropic.com/v1"),
            Self::Gemini => Some("https://generativelanguage.googleapis.com/v1beta"),
            Self::Elevenlabs => Some("https://api.elevenlabs.io/v1"),
            Self::Ollama | Self::OpenaiCompatible => None,
        }
    }
}

impl FromStr for AiProviderKind {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "openrouter" => Ok(Self::Openrouter),
            "openai" => Ok(Self::Openai),
            "anthropic" => Ok(Self::Anthropic),
            "gemini" => Ok(Self::Gemini),
            "elevenlabs" => Ok(Self::Elevenlabs),
            "ollama" => Ok(Self::Ollama),
            "openai_compatible" => Ok(Self::OpenaiCompatible),
            _ => Err(()),
        }
    }
}

/// AI-B02: the model chosen for one job (text/speech, primary/fallback).
#[model(table = "ai_settings")]
pub struct AiSettings {
    pub id: Uuid,
    pub slot: String,
    pub provider: String,
    pub model: String,
    #[default]
    pub is_local: bool,
    pub last_tested_at: Option<Timestamp>,
    pub last_test_ok: Option<bool>,
    pub last_test_error: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// AI-B02: one connected provider: its endpoint and its key, stored encrypted with `APP_KEY` and never
/// serialized or read from `.env`.
#[model(table = "ai_providers")]
pub struct AiConnection {
    pub id: Uuid,
    pub provider: String,
    pub base_url: Option<String>,
    #[serde(skip)]
    pub api_key: Option<Encrypted<String>>,
    #[default]
    pub is_local: bool,
    pub verified_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// AI-B01: only administrators can inspect, configure, or test AI provider settings.
pub struct AiSettingsPolicy;

#[policy]
impl AiSettingsPolicy {
    pub fn view(user: &User) -> bool {
        user.is_admin()
    }

    pub fn update(user: &User) -> bool {
        user.is_admin()
    }
}
