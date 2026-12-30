//! ASST-C07: the live voice services, which the AI SDK does not cover. The server opens each call with the workspace's
//! key, which the browser never receives; the sound then goes straight between the browser and the service.
//!
//! Both take the browser's WebRTC offer from here.

use laravel::http::client::{self, PendingRequest, Response};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde::Serialize;
use serde_json::{Value, json};

use crate::actions::settings;
use crate::ai::egress::{self, ValidatedEndpoint};
use crate::ai::providers::{self, PolicyRefusal};
use crate::models::{AiProviderKind, CallSpeaker, CallUsage};
use crate::support::settings::{CALL_MODELS, GEMINI_VOICES, OPENAI_VOICES};

/// OpenAI cuts a call off after an hour, and Gemini is held to the same.
pub const LONGEST_SECONDS: u64 = 55 * 60;
/// Writes down what the member says, for the captions and the transcript.
const TRANSCRIBER: &str = "gpt-transcribe";

/// Hundredths of a micro-dollar a token, from the price lists of December 2026.
#[derive(Clone, Copy)]
struct Prices {
    text_in: u64,
    text_cached: u64,
    audio_in: u64,
    audio_cached: u64,
    text_out: u64,
    audio_out: u64,
    /// For each second of the call, whoever speaks.
    second: u64,
}

const FULL: Prices = Prices {
    text_in: 400,
    text_cached: 40,
    audio_in: 3_200,
    audio_cached: 40,
    text_out: 2_400,
    audio_out: 6_400,
    second: TRANSCRIBED_SECOND,
};
const MINI: Prices = Prices {
    text_in: 60,
    text_cached: 6,
    audio_in: 1_000,
    audio_cached: 30,
    text_out: 240,
    audio_out: 2_000,
    second: TRANSCRIBED_SECOND,
};
/// Gemini does not say what it read from its cache, so all of it counts in full.
const GEMINI: Prices = Prices {
    text_in: 75,
    text_cached: 75,
    audio_in: 300,
    audio_cached: 300,
    text_out: 450,
    audio_out: 1_200,
    second: 0,
};
/// What `TRANSCRIBER` costs a second. The whole call is counted, so it errs high.
const TRANSCRIBED_SECOND: u64 = 7_500;

/// What the workspace chose for its calls: `ai.assistant_call_model` or `ai.assistant_call_voice`.
pub async fn chosen(key: &str) -> laravel::Result<String> {
    Ok(settings::get(key).await?.as_str().unwrap_or_default().to_owned())
}

/// Whose model it is.
pub fn provider_of(model: &str) -> AiProviderKind {
    CALL_MODELS
        .iter()
        .find(|(id, _)| *id == model)
        .map_or(AiProviderKind::Openai, |(_, provider)| *provider)
}

pub struct Service {
    pub provider: AiProviderKind,
    pub endpoint: ValidatedEndpoint,
    key: String,
}

/// The workspace's connection to `provider`, or why no call can go through it.
pub async fn service(provider: AiProviderKind) -> laravel::Result<Result<Service, PolicyRefusal>> {
    let connection = match providers::load_connection(provider).await? {
        Some(Some(connection)) => connection,
        Some(None) => return Ok(Err(PolicyRefusal::CredentialsUnreadable)),
        None => return Ok(Err(PolicyRefusal::NotConfigured)),
    };
    let local_only = settings::get("ai.local_only").await?.as_bool().unwrap_or(false);
    let endpoint = match egress::validate_endpoint(provider, connection.base_url.as_deref(), local_only) {
        Ok(endpoint) => endpoint,
        Err(error) => return Ok(Err(PolicyRefusal::DestinationBlocked(error.code()))),
    };

    Ok(connection
        .api_key
        .map(|sealed| sealed.into_inner())
        .filter(|key| !key.is_empty())
        .map(|key| Service {
            provider,
            endpoint,
            key,
        })
        .ok_or(PolicyRefusal::MissingApiKey))
}

/// How the voice behaves for the whole call. The browser may change it, so nothing here is relied on for permission.
pub struct Session<'a> {
    pub model: &'a str,
    pub voice: &'a str,
    pub instructions: &'a str,
    /// Each with its `name`, `description` and `parameters`.
    pub tools: Vec<Value>,
    /// What was said before, oldest first.
    pub said: Vec<(CallSpeaker, String)>,
    /// One sentence to say, and nothing else.
    pub say: Option<&'a str>,
}

pub struct Dialled {
    /// The service's SDP answer to the browser's offer.
    pub answer: String,
    /// What the browser sends as soon as it is connected.
    pub events: Vec<Value>,
    /// The call's id where the server can end it: at OpenAI alone.
    pub call_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialError {
    /// The key is wrong, or may not hold calls.
    KeyRefused,
    Unreachable,
}

/// A voice to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
    /// The service's own word or two about it.
    pub note: String,
}

impl Service {
    fn authorized(&self, request: PendingRequest) -> PendingRequest {
        let request = request.timeout(15.seconds());

        match self.provider {
            AiProviderKind::Gemini => request.header("x-goog-api-key", &self.key),
            _ => request.token(&self.key),
        }
    }

    /// Opens a call for the browser's SDP `offer`. Why one was not opened is logged.
    pub async fn dial(&self, session: Session<'_>, offer: &str) -> Result<Dialled, DialError> {
        match self.provider {
            AiProviderKind::Gemini => self.dial_gemini(session, offer).await,
            _ => self.dial_openai(session, offer).await,
        }
    }

    async fn dial_openai(&self, session: Session<'_>, offer: &str) -> Result<Dialled, DialError> {
        let config = json!({
            "type": "realtime",
            "model": session.model,
            "instructions": session.instructions,
            "output_modalities": ["audio"],
            "max_output_tokens": 4096,
            "audio": {
                "input": {
                    "transcription": { "model": TRANSCRIBER },
                    // Waits for the end of the thought rather than for a pause, and falls silent when spoken over.
                    "turn_detection": { "type": "semantic_vad", "create_response": true, "interrupt_response": true },
                },
                "output": { "voice": session.voice },
            },
            "tools": functions(&session.tools),
            "tool_choice": "auto",
        });
        // Written by hand: the client's multipart fields cannot carry a content type without becoming files.
        let boundary = Uuid::new_v4().simple().to_string();
        let part = |name: &str, kind: &str, content: &str| {
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\nContent-Type: {kind}\r\n\r\n{content}\r\n"
            )
        };
        let body = format!(
            "{}{}--{boundary}--\r\n",
            part("sdp", "application/sdp", &whole_sdp(offer)),
            part("session", "application/json", &config.to_string()),
        );
        let response = self
            .send(
                client::post(format!("{}/realtime/calls", self.endpoint.canonical_url))
                    .body(body, format!("multipart/form-data; boundary={boundary}")),
            )
            .await?;

        // Without its id a call could not be ended from here, so it is not begun.
        let call_id = response
            .header("location")
            .and_then(|place| place.rsplit('/').next())
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| unexpected("OpenAI"))?;

        Ok(Dialled {
            answer: response.text().into_owned(),
            events: openai_events(&session),
            call_id: Some(call_id),
        })
    }

    async fn dial_gemini(&self, session: Session<'_>, offer: &str) -> Result<Dialled, DialError> {
        let mut config = json!({
            "model": session.model,
            // The service keeps nothing of the call.
            "store": false,
            "system_instruction": session.instructions,
            "tools": functions(&session.tools),
            "generation_config": {
                "thinking_level": "low",
                "speech_config": [{ "voice": session.voice }],
            },
        });
        if !session.said.is_empty() {
            let steps = session.said.iter().map(|(who, text)| {
                let step = match who {
                    CallSpeaker::User => "user_input",
                    CallSpeaker::Assistant => "model_output",
                };
                json!({ "type": step, "content": [{ "type": "text", "text": text }] })
            });
            config["input"] = steps.collect();
            config["input_mode"] = json!("silent");
        }
        let calls = format!("{}/interactions", self.endpoint.canonical_url);
        let opened: Value = self
            .send(client::post(&calls).json(&config))
            .await?
            .json()
            .map_err(|_| unexpected("Gemini"))?;
        let id = opened["id"].as_str().ok_or_else(|| unexpected("Gemini"))?;
        let joined: Value = self
            .send(client::post(format!("{calls}/{id}:webrtc")).json(json!({ "offer_sdp": whole_sdp(offer) })))
            .await?
            .json()
            .map_err(|_| unexpected("Gemini"))?;
        let answer = joined["answer_sdp"].as_str().ok_or_else(|| unexpected("Gemini"))?;

        Ok(Dialled {
            answer: answer.to_owned(),
            events: session
                .say
                .map(|sentence| {
                    json!({
                        "event_type": "input",
                        "content": [{ "type": "text", "text": say_exactly(sentence) }],
                    })
                })
                .into_iter()
                .collect(),
            call_id: None,
        })
    }

    async fn send(&self, request: PendingRequest) -> Result<Response, DialError> {
        let response = self.authorized(request).await.map_err(|error| {
            tracing::warn!(%error, "The voice service could not be reached");
            DialError::Unreachable
        })?;
        if response.successful() {
            return Ok(response);
        }
        let said: String = response.text().chars().take(300).collect();
        tracing::warn!(status = %response.status(), said, "The voice service refused a call");

        Err(match response.status().as_u16() {
            401 | 403 => DialError::KeyRefused,
            _ => DialError::Unreachable,
        })
    }

    /// Ends a call at OpenAI, whatever the browser does. A call that is over already is no trouble.
    pub async fn hang_up(&self, call_id: &str) {
        let ended = self
            .authorized(client::post(format!(
                "{}/realtime/calls/{call_id}/hangup",
                self.endpoint.canonical_url
            )))
            .timeout(5.seconds())
            .await;

        match ended {
            Ok(response) if response.successful() || response.status() == 404 => {}
            Ok(response) => tracing::warn!(status = %response.status(), "A voice call was not hung up"),
            Err(error) => tracing::warn!(%error, "A voice call was not hung up"),
        }
    }

    /// The voice chosen for calls, or the first of this service when the one chosen belongs to another.
    pub async fn voice(&self) -> laravel::Result<String> {
        let saved = chosen("ai.assistant_call_voice").await?;
        let listed = names(self.provider);

        Ok(if listed.iter().any(|(id, _)| *id == saved) {
            saved
        } else {
            listed[0].0.to_owned()
        })
    }
}

fn names(provider: AiProviderKind) -> &'static [(&'static str, &'static str)] {
    match provider {
        AiProviderKind::Gemini => GEMINI_VOICES,
        _ => OPENAI_VOICES,
    }
}

/// ASST-C11: the voices to choose from.
pub fn voices(provider: AiProviderKind) -> Vec<Voice> {
    names(provider)
        .iter()
        .map(|(name, note)| Voice {
            id: (*name).to_owned(),
            name: name[..1].to_uppercase() + &name[1..],
            note: (*note).to_owned(),
        })
        .collect()
}

fn unexpected(service: &str) -> DialError {
    tracing::warn!(service, "The voice service answered with something unexpected");
    DialError::Unreachable
}

/// The last line of an SDP ends like the others, and input arrives here trimmed.
fn whole_sdp(offer: &str) -> String {
    format!("{}\r\n", offer.trim_end())
}

fn say_exactly(sentence: &str) -> String {
    format!("Say exactly this and nothing else: {sentence}")
}

fn functions(tools: &[Value]) -> Vec<Value> {
    tools
        .iter()
        .map(|tool| {
            let mut function = json!({ "type": "function" });
            for (key, value) in tool.as_object().into_iter().flatten() {
                function[key] = value.clone();
            }
            function
        })
        .collect()
}

/// What was said before, or the sentence to say, in OpenAI's events.
fn openai_events(session: &Session<'_>) -> Vec<Value> {
    let said = session.said.iter().map(|(who, text)| {
        let (role, kind) = match who {
            CallSpeaker::Assistant => ("assistant", "output_text"),
            CallSpeaker::User => ("user", "input_text"),
        };
        json!({
            "type": "conversation.item.create",
            "item": { "type": "message", "role": role, "content": [{ "type": kind, "text": text }] },
        })
    });
    let say = session.say.map(|sentence| {
        json!({
            "type": "response.create",
            "response": { "instructions": say_exactly(sentence) },
        })
    });

    said.chain(say).collect()
}

/// ASST-C09: what a call held with `model` cost so far, in micro-dollars.
pub fn cost_micros(model: &str, usage: CallUsage, seconds: u64) -> u64 {
    let prices = match model {
        "gpt-realtime-2.1-mini" => MINI,
        "gemini-live-1" => GEMINI,
        _ => FULL,
    };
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
        .saturating_add(seconds.saturating_mul(prices.second))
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
        assert_eq!(cost_micros("gpt-realtime-2.1", usage, 60), 73_140);
        // 240 + 36, 10,000 + 300, 240 + 10,000, and the same 4,500.
        assert_eq!(cost_micros("gpt-realtime-2.1-mini", usage, 60), 25_316);
        assert_eq!(cost_micros("gpt-realtime-2.1", CallUsage::default(), 0), 0);
        // 750 + 6,000 in, 450 + 6,000 out, and nothing for the minute.
        assert_eq!(cost_micros("gemini-live-1", usage, 60), 13_200);
        // More read back than was sent cannot be: it is the browser that says so.
        let odd = CallUsage {
            audio_in: 10,
            audio_cached: u64::MAX,
            audio_out: u64::MAX,
            ..CallUsage::default()
        };
        assert!(cost_micros("gpt-realtime-2.1", odd, u64::MAX) > 0);
    }
}
