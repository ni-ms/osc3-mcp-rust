//! Provider configuration and the multi-turn tool-calling loop.
//! OpenRouter, Google AI Studio, and Ollama use OpenAI-compatible chat APIs.

use crate::SineParams;
use crate::ai::tools;
use crate::jobs::JobTicket;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use vizia_plug::vizia::prelude::*;

use super::chat_ui::{ChatEvent, Role};

/// Hard cap on tool-call rounds to avoid runaway chains.
const MAX_ROUNDS: usize = 8;

/// Google's OpenAI-compatible chat-completions endpoint.
pub const GEMINI_URL: &str =
    "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions";
pub const DEFAULT_GEMINI_MODEL: &str = "gemini-3.8-flash";

/// OpenRouter's OpenAI-compatible chat-completions endpoint.
pub const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/chat/completions";

/// Default model slug — cheap, fast, and supports both tool calls and audio
/// input (the latter is needed by the Audio Copy "AI Match").
pub const DEFAULT_MODEL: &str = "google/gemini-2.5-flash";

/// Quick-pick model slugs surfaced in settings. Any OpenRouter slug can be typed
/// in by hand; these are just shortcuts. Only tool-call-capable models work.
pub const SUGGESTED_MODELS: &[(&str, &str)] = &[
    ("google/gemini-2.5-flash", "Gemini Flash"),
    ("openai/gpt-4o-mini", "GPT-4o mini"),
    ("anthropic/claude-3.5-sonnet", "Claude Sonnet"),
];

/// Default base URL for a local [Ollama](https://ollama.com) server. Ollama
/// exposes an OpenAI-compatible `/v1/chat/completions` endpoint, so the same
/// request/response code path works once the URL and auth are swapped.
pub const DEFAULT_OLLAMA_URL: &str = "http://localhost:11434";

/// Default local model. Must be pulled first (`ollama pull llama3.1`).
pub const DEFAULT_OLLAMA_MODEL: &str = "llama3.1";

/// Quick-pick local models. Only **tool-calling capable** models work with the
/// agentic loop; these are common ones. Pull them with `ollama pull <name>`.
pub const SUGGESTED_OLLAMA_MODELS: &[(&str, &str)] = &[
    ("llama3.1", "Llama 3.1"),
    ("qwen2.5", "Qwen 2.5"),
    ("mistral-nemo", "Mistral Nemo"),
];

/// Which backend the AI features talk to. All use the OpenAI-compatible
/// chat-completions shape, so only the endpoint URL and auth differ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, Data)]
#[serde(rename_all = "snake_case")]
pub enum AiProvider {
    /// Hosted gateway at [openrouter.ai](https://openrouter.ai); needs an API key.
    #[default]
    OpenRouter,
    /// Local server; no key, model runs on the user's machine.
    Ollama,
    /// Direct Gemini API using a key from Google AI Studio.
    GoogleAiStudio,
}

fn default_model() -> String {
    DEFAULT_MODEL.to_string()
}
fn default_ollama_url() -> String {
    DEFAULT_OLLAMA_URL.to_string()
}
fn default_ollama_model() -> String {
    DEFAULT_OLLAMA_MODEL.to_string()
}
fn default_gemini_model() -> String {
    DEFAULT_GEMINI_MODEL.to_string()
}
fn default_temperature() -> f32 {
    0.7
}

/// AI settings, persisted to `<config-dir>/TripleOscSynth/config.json` rather
/// than host/project state (so the API key is not embedded in shared projects).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AiConfig {
    /// Active backend; each provider keeps separate credentials and model settings.
    #[serde(default)]
    pub provider: AiProvider,
    #[serde(default)]
    pub api_key: String,
    /// OpenRouter model slug, e.g. `openai/gpt-4o`.
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default)]
    pub gemini_api_key: String,
    #[serde(default = "default_gemini_model")]
    pub gemini_model: String,
    /// Base URL of the local Ollama server (no trailing `/v1/...`).
    #[serde(default = "default_ollama_url")]
    pub ollama_url: String,
    /// Local model name, e.g. `llama3.1`.
    #[serde(default = "default_ollama_model")]
    pub ollama_model: String,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: AiProvider::default(),
            api_key: String::new(),
            model: default_model(),
            gemini_api_key: String::new(),
            gemini_model: default_gemini_model(),
            ollama_url: default_ollama_url(),
            ollama_model: default_ollama_model(),
            temperature: default_temperature(),
        }
    }
}

impl AiConfig {
    fn path() -> std::path::PathBuf {
        crate::ai::preset::app_dir().join("config.json")
    }

    /// Load config. If the file is missing, write out a default one so users
    /// have a documented file to edit (e.g. to paste a key without the GUI). A
    /// present-but-unparseable file is left untouched and defaults are used, so
    /// a hand-edit with a typo isn't silently clobbered.
    pub fn load() -> Self {
        Self::load_from(&Self::path())
    }

    fn load_from(path: &std::path::Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let mut cfg: Self = serde_json::from_str(&text).unwrap_or_default();
                // An OpenRouter slug always contains a '/'. A bare value (e.g. a
                // leftover Gemini enum like "Gemini25Flash" from an older config)
                // would 404, so fall back to the default instead.
                if !cfg.model.contains('/') {
                    cfg.model = default_model();
                }
                cfg
            }
            Err(_) => {
                let cfg = Self::default();
                let _ = cfg.save_to(path);
                cfg
            }
        }
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::path())
    }

    fn save_to(&self, path: &std::path::Path) -> Result<(), String> {
        let dir = path.parent().ok_or("config path has no parent")?;
        std::fs::create_dir_all(dir).map_err(|e| format!("create config dir: {e}"))?;
        let json = serde_json::to_string_pretty(self).map_err(|e| format!("serialize: {e}"))?;
        std::fs::write(path, json).map_err(|e| format!("write config: {e}"))
    }

    /// The chat-completions URL for the active provider. Ollama's local server
    /// mirrors OpenRouter's OpenAI-compatible route under `<base>/v1/...`.
    pub fn chat_endpoint(&self) -> String {
        match self.provider {
            AiProvider::OpenRouter => OPENROUTER_URL.to_string(),
            AiProvider::GoogleAiStudio => GEMINI_URL.to_string(),
            AiProvider::Ollama => {
                let base = self.ollama_url.trim().trim_end_matches('/');
                let base = if base.is_empty() {
                    DEFAULT_OLLAMA_URL
                } else {
                    base
                };
                format!("{base}/v1/chat/completions")
            }
        }
    }

    /// The model name to send in the request body for the active provider.
    pub fn request_model(&self) -> String {
        match self.provider {
            AiProvider::OpenRouter => self.model.trim().to_string(),
            AiProvider::GoogleAiStudio => self.gemini_model.trim().to_string(),
            AiProvider::Ollama => self.ollama_model.trim().to_string(),
        }
    }

    /// `Some(message)` if the active provider isn't usable yet (missing key /
    /// model), suitable for showing to the user; `None` when ready to send.
    pub fn readiness_error(&self) -> Option<String> {
        match self.provider {
            AiProvider::OpenRouter if self.api_key.trim().is_empty() => Some(
                "Set your OpenRouter API key in the settings gear (⚙, top-right) first."
                    .to_string(),
            ),
            AiProvider::GoogleAiStudio if self.gemini_api_key.trim().is_empty() => {
                Some("Set your Google AI Studio API key in settings (⚙) first.".to_string())
            }
            AiProvider::GoogleAiStudio if self.gemini_model.trim().is_empty() => {
                Some("Set a Gemini model in settings (⚙).".to_string())
            }
            AiProvider::Ollama if self.ollama_model.trim().is_empty() => Some(
                "Set an Ollama model in the settings gear (⚙, top-right). Make sure Ollama is \
                 running (`ollama serve`) and the model is pulled (`ollama pull <model>`)."
                    .to_string(),
            ),
            _ => None,
        }
    }

    /// Explain provider errors without directing Google users to OpenRouter.
    pub fn api_error(&self, code: u16, detail: &str) -> String {
        let provider = match self.provider {
            AiProvider::OpenRouter => "OpenRouter",
            AiProvider::GoogleAiStudio => "Google AI Studio",
            AiProvider::Ollama => "Ollama",
        };
        let message = match code {
            401 | 403 => format!("Unauthorized ({code}): check your {provider} API key and access in settings (⚙)."),
            400 if self.provider == AiProvider::GoogleAiStudio =>
                "Google AI Studio rejected the request (400): check your API key and Gemini model in settings (⚙).".into(),
            402 => format!("Payment required (402): check your {provider} account credits or choose another model."),
            404 => format!("Model not found (404): check the {provider} model name in settings (⚙)."),
            429 => format!("Rate limited (429): check your {provider} quota, wait a moment, or choose another model."),
            _ => format!("API error {code}"),
        };
        format!("{message}\n\n{detail}")
    }

    /// Build a POST request to the active provider's chat endpoint with `body`.
    /// Each hosted provider gets its own Bearer key; Ollama needs no auth.
    pub fn build_chat_request(
        &self,
        client: &reqwest::Client,
        body: &Value,
    ) -> reqwest::RequestBuilder {
        let mut req = client.post(self.chat_endpoint()).json(body);
        match self.provider {
            AiProvider::OpenRouter => {
                req = req
                    .bearer_auth(self.api_key.trim())
                    .header("HTTP-Referer", "https://github.com/osc3-mcp-rust")
                    .header("X-Title", "TripleOscSynth");
            }
            AiProvider::GoogleAiStudio => {
                req = req.bearer_auth(self.gemini_api_key.trim());
            }
            AiProvider::Ollama => {}
        }
        req
    }
}

fn system_prompt() -> &'static str {
    concat!(
        "You are an expert sound designer embedded in a triple-oscillator subtractive synthesizer. ",
        "Each of the 3 oscillators has a waveform, frequency, detune, phase, gain, octave, and unison ",
        "controls; there is a multimode filter (cutoff/resonance/drive), an ADSR amplitude envelope, ",
        "and a separate ADSR filter envelope whose depth is set by filter_env_amount (in octaves).\n\n",
        "Design sounds by calling set_parameter (call it many times for one request). To tweak or copy ",
        "the existing sound, call get_state first. Save with save_preset, recall with load_preset, and ",
        "use list_presets to discover names. After making changes, reply with a short, friendly summary ",
        "of what you did. Choose musically sensible values within each parameter's stated range."
    )
}

fn role_str(role: Role) -> &'static str {
    match role {
        Role::User => "user",
        _ => "assistant",
    }
}

/// Kept as a narrow adapter for gateways accepting either JSON text or objects.
fn parse_arguments(raw: &Value) -> Result<Value, String> {
    tools::parse_arguments(raw)
}

const NETWORK_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

#[cfg(test)]
#[path = "network_tests.rs"]
mod network_tests;

/// Shared bounded request/body boundary; feature-specific prompts and round
/// counts remain in their own runners.
pub(crate) async fn request_response(
    client: &reqwest::Client,
    cfg: &AiConfig,
    body: &Value,
    ticket: &JobTicket,
) -> Result<Value, String> {
    request_response_with_timeout(client, cfg, body, ticket, NETWORK_TIMEOUT).await
}

async fn request_response_with_timeout(
    client: &reqwest::Client,
    cfg: &AiConfig,
    body: &Value,
    ticket: &JobTicket,
    limit: Duration,
) -> Result<Value, String> {
    let exchange = async {
        let mut response = cfg
            .build_chat_request(client, body)
            .send()
            .await
            .map_err(|error| format!("Network error: {error}"))?;
        let status = response.status();
        if response
            .content_length()
            .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
        {
            return Err("AI response exceeded the 4 MiB limit".to_string());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| format!("Network body error: {error}"))?
        {
            if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
                return Err("AI response exceeded the 4 MiB limit".to_string());
            }
            bytes.extend_from_slice(&chunk);
        }
        if !status.is_success() {
            let detail = String::from_utf8_lossy(&bytes)
                .chars()
                .take(300)
                .collect::<String>();
            return Err(cfg.api_error(status.as_u16(), &detail));
        }
        let payload: Value = serde_json::from_slice(&bytes)
            .map_err(|error| format!("Could not parse response: {error}"))?;
        validate_response(&payload)?;
        Ok(payload)
    };
    match tools::bounded(ticket, limit, exchange).await {
        Ok(result) => result,
        Err(tools::CommandOutcome::Cancelled) => Err("Request cancelled".into()),
        Err(_) => Err(format!(
            "Network request timed out after {:.2} seconds",
            limit.as_secs_f32()
        )),
    }
}

fn validate_response(payload: &Value) -> Result<(), String> {
    let message = payload
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|choices| choices.first())
        .and_then(|choice| choice.get("message"))
        .and_then(Value::as_object)
        .ok_or("Invalid AI response: expected choices[0].message")?;
    let tool_calls = match message.get("tool_calls") {
        Some(Value::Array(calls)) => calls.as_slice(),
        None | Some(Value::Null) => &[],
        _ => return Err("Invalid AI response: tool_calls must be an array".into()),
    };
    match message.get("content") {
        Some(Value::String(_)) => (),
        None | Some(Value::Null) if !tool_calls.is_empty() => (),
        _ => return Err("Invalid AI response: expected text content or tool calls".into()),
    }
    for call in tool_calls {
        if call
            .get("id")
            .and_then(Value::as_str)
            .is_none_or(|id| id.is_empty())
            || call
                .get("function")
                .and_then(|function| function.get("name"))
                .and_then(Value::as_str)
                .is_none_or(|name| name.is_empty())
            || call
                .get("function")
                .and_then(|function| function.get("arguments"))
                .is_none()
        {
            return Err("Invalid AI response: incomplete tool call".into());
        }
    }
    Ok(())
}

/// Run a full request/response exchange, executing any tool calls in-plugin and
/// looping until the model returns a plain-text reply. Current operations emit
/// an identified success/error completion; cancelled or obsolete work exits
/// quietly and cannot clear a newer operation's state.
pub async fn run_conversation(
    proxy: &mut ContextProxy,
    params: &SineParams,
    cfg: &AiConfig,
    convo: Vec<(Role, String)>,
    ticket: JobTicket,
    client: &reqwest::Client,
) {
    let model = cfg.request_model();

    // Seed the conversation: system prompt + the visible chat history (skip the
    // tool log lines, which aren't part of the model-visible turn structure).
    let mut messages: Vec<Value> = Vec::with_capacity(convo.len() + 1);
    messages.push(json!({ "role": "system", "content": system_prompt() }));
    for (role, text) in convo.iter().filter(|(r, _)| *r != Role::Tool) {
        messages.push(json!({ "role": role_str(*role), "content": text }));
    }

    let mut executor = tools::ToolExecutor::new(params, &ticket, tools::CommandTarget::Chat);

    for _ in 0..MAX_ROUNDS {
        // Bail out between rounds if the user pressed Stop. The UI already reset
        // its "sending" state, so we exit quietly without another Receive.
        if !ticket.is_current() {
            return;
        }

        let body = json!({
            "model": model,
            "messages": messages,
            "tools": tools::tool_schema(),
            "temperature": cfg.temperature,
        });

        let payload = match request_response(client, cfg, &body, &ticket).await {
            Ok(payload) => payload,
            Err(error) => {
                if ticket.is_current() {
                    let _ = proxy.emit(ChatEvent::Receive(ticket.clone(), error));
                }
                return;
            }
        };

        let message = payload["choices"][0]["message"].clone();
        let tool_calls = message["tool_calls"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let text = message["content"].as_str().unwrap_or("").to_string();

        if tool_calls.is_empty() {
            let reply = if text.trim().is_empty() {
                "Done.".to_string()
            } else {
                text
            };
            let _ = proxy.emit(ChatEvent::Receive(ticket.clone(), reply));
            return;
        }

        // Don't apply a fresh batch of parameter writes if the user stopped
        // while the request was in flight.
        if !ticket.is_current() {
            return;
        }

        // Echo the assistant's tool-call turn verbatim, then append one tool
        // result message per call (matched back by tool_call_id).
        messages.push(message);

        for call in &tool_calls {
            let id = call["id"].as_str().unwrap_or_default();
            let name = call["function"]["name"].as_str().unwrap_or_default();
            let result = match parse_arguments(&call["function"]["arguments"]) {
                Ok(args) => executor.dispatch(proxy, name, &args).await,
                Err(error) => tools::CommandOutcome::Failed(error).value(),
            };
            if !ticket.is_current() {
                return;
            }
            messages.push(json!({
                "role": "tool",
                "tool_call_id": id,
                "content": result.to_string(),
            }));
        }
    }

    let _ = proxy.emit(ChatEvent::Receive(
        ticket.clone(),
        "Stopped after too many tool calls — try a more specific request.".to_string(),
    ));
}

#[cfg(test)]
#[path = "llm_tests.rs"]
mod tests;
