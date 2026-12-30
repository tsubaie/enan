//! ASST-C07: OpenAI's Realtime API, which the AI SDK does not cover. The server opens the call with the workspace's key;
//! the sound then goes straight between the browser and OpenAI.

use laravel::http::client;
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::actions::settings;
use crate::ai::egress::{self, ValidatedEndpoint};
use crate::ai::providers::{self, PolicyRefusal};
use crate::models::{AiProviderKind, CallUsage};
use crate::support::settings::CALL_MODELS;

/// Writes down what the member says, for the captions and the transcript.
const TRANSCRIBER: &str = "gpt-transcribe";

/// Hundredths of a micro-dollar a token, from OpenAI's price list of December 2026.
struct Prices {
    text_in: u64,
    text_cached: u64,
    audio_in: u64,
    audio_cached: u64,
    text_out: u64,
    audio_out: u64,
}

const FULL: Prices = Prices {
    text_in: 400,
    text_cached: 40,
    audio_in: 3_200,
    audio_cached: 40,
    text_out: 2_400,
    audio_out: 6_400,
};
const MINI: Prices = Prices {
    text_in: 60,
    text_cached: 6,
    audio_in: 1_000,
    audio_cached: 30,
    text_out: 240,
    audio_out: 2_000,
};
/// Hundredths of a micro-dollar for a second of `TRANSCRIBER`. The whole call is counted, so it errs high.
const TRANSCRIBED_SECOND: u64 = 7_500;

/// What the workspace chose for its calls: `ai.assistant_call_model` or `ai.assistant_call_voice`.
pub async fn chosen(key: &str) -> laravel::Result<String> {
    Ok(settings::get(key).await?.as_str().unwrap_or_default().to_owned())
}

pub struct Service {
    pub endpoint: ValidatedEndpoint,
    key: String,
}

/// The workspace's OpenAI connection, or why no call can go through it.
pub async fn service() -> laravel::Result<Result<Service, PolicyRefusal>> {
    let connection = match providers::load_connection(AiProviderKind::Openai).await? {
        Some(Some(connection)) => connection,
        Some(None) => return Ok(Err(PolicyRefusal::CredentialsUnreadable)),
        None => return Ok(Err(PolicyRefusal::NotConfigured)),
    };
    let local_only = settings::get("ai.local_only").await?.as_bool().unwrap_or(false);
    let endpoint = match egress::validate_endpoint(AiProviderKind::Openai, connection.base_url.as_deref(), local_only) {
        Ok(endpoint) => endpoint,
        Err(error) => return Ok(Err(PolicyRefusal::DestinationBlocked(error.code()))),
    };

    Ok(connection
        .api_key
        .map(|sealed| sealed.into_inner())
        .filter(|key| !key.is_empty())
        .map(|key| Service { endpoint, key })
        .ok_or(PolicyRefusal::MissingApiKey))
}

/// How the voice behaves for the whole call. The browser may change it, so nothing here is relied on for permission.
pub fn session(model: &str, voice: &str, instructions: &str, tools: Vec<Value>) -> Value {
    json!({
        "type": "realtime",
        "model": model,
        "instructions": instructions,
        "output_modalities": ["audio"],
        "max_output_tokens": 4096,
        "audio": {
            "input": {
                "transcription": { "model": TRANSCRIBER },
                // Waits for the end of the thought rather than for a pause, and falls silent when spoken over.
                "turn_detection": { "type": "semantic_vad", "create_response": true, "interrupt_response": true },
            },
            "output": { "voice": voice },
        },
        "tools": tools,
        "tool_choice": "auto",
    })
}

pub struct Dialled {
    pub call_id: String,
    /// The SDP answer the browser completes the connection with.
    pub answer: String,
}

impl Service {
    /// Opens a call for the browser's SDP `offer`. Nothing when OpenAI did not take it, which is logged.
    pub async fn dial(&self, session: &Value, offer: &str) -> Option<Dialled> {
        // Written by hand: the client's multipart fields cannot carry a content type without becoming files.
        let boundary = Uuid::new_v4().simple().to_string();
        let part = |name: &str, kind: &str, content: &str| {
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\nContent-Type: {kind}\r\n\r\n{content}\r\n"
            )
        };
        let body = format!(
            "{}{}--{boundary}--\r\n",
            // The last line of an SDP ends like the others, and input arrives here trimmed.
            part("sdp", "application/sdp", &format!("{}\r\n", offer.trim_end())),
            part("session", "application/json", &session.to_string()),
        );
        let sent = client::post(format!("{}/realtime/calls", self.endpoint.canonical_url))
            .token(&self.key)
            .timeout(15.seconds())
            .body(body, format!("multipart/form-data; boundary={boundary}"))
            .await;

        let response = match sent {
            Ok(response) => response,
            Err(error) => {
                tracing::warn!(%error, "The voice service could not be reached");
                return None;
            }
        };
        let answer = response.text().into_owned();
        // Without its id a call could not be ended from here, so it is not begun.
        let call_id = response
            .header("location")
            .and_then(|place| place.rsplit('/').next())
            .filter(|id| !id.is_empty())
            .map(str::to_owned);

        match call_id {
            Some(call_id) if response.successful() => Some(Dialled { call_id, answer }),
            _ => {
                let said: String = answer.chars().take(300).collect();
                tracing::warn!(status = %response.status(), said, "The voice service refused a call");
                None
            }
        }
    }

    /// Ends a call at OpenAI, whatever the browser does. A call that is over already is no trouble.
    pub async fn hang_up(&self, call_id: &str) {
        let ended = client::post(format!(
            "{}/realtime/calls/{call_id}/hangup",
            self.endpoint.canonical_url
        ))
        .token(&self.key)
        .timeout(5.seconds())
        .await;

        match ended {
            Ok(response) if response.successful() || response.status() == 404 => {}
            Ok(response) => tracing::warn!(status = %response.status(), "A voice call was not hung up"),
            Err(error) => tracing::warn!(%error, "A voice call was not hung up"),
        }
    }
}

/// ASST-C09: what a call held with `model` cost so far, in micro-dollars.
pub fn cost_micros(model: &str, usage: CallUsage, seconds: u64) -> u64 {
    let prices = if model == CALL_MODELS[1] { MINI } else { FULL };
    let charge = |tokens: u64, price: u64, cached: u64, cached_price: u64| {
        let cached = cached.min(tokens);

        (tokens - cached)
            .saturating_mul(price)
            .saturating_add(cached.saturating_mul(cached_price))
    };

    charge(usage.text_in, prices.text_in, usage.text_cached, prices.text_cached)
        .saturating_add(charge(
            usage.audio_in,
            prices.audio_in,
            usage.audio_cached,
            prices.audio_cached,
        ))
        .saturating_add(usage.text_out.saturating_mul(prices.text_out))
        .saturating_add(usage.audio_out.saturating_mul(prices.audio_out))
        .saturating_add(seconds.saturating_mul(TRANSCRIBED_SECOND))
        .div_ceil(100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asst_c09_a_call_costs_its_tokens_and_its_minutes() {
        let usage = CallUsage {
            text_in: 1_000,
            text_cached: 600,
            audio_in: 2_000,
            audio_cached: 1_000,
            text_out: 100,
            audio_out: 500,
        };

        // 1,600 + 240 for text, 32,000 + 400 for sound in, 2,400 + 32,000 out, and 4,500 for a minute written down.
        assert_eq!(cost_micros(CALL_MODELS[0], usage, 60), 73_140);
        // 240 + 36, 10,000 + 300, 240 + 10,000, and the same 4,500.
        assert_eq!(cost_micros(CALL_MODELS[1], usage, 60), 25_316);
        assert_eq!(cost_micros(CALL_MODELS[0], CallUsage::default(), 0), 0);
        // More read back than was sent cannot be: it is the browser that says so.
        let odd = CallUsage {
            audio_in: 10,
            audio_cached: u64::MAX,
            audio_out: u64::MAX,
            ..CallUsage::default()
        };
        assert!(cost_micros(CALL_MODELS[0], odd, u64::MAX) > 0);
    }
}
