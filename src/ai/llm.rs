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
use super::cli_agent::{self, CliKind};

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

/// Default OpenCode model. OpenCode expects `provider/model` slugs.
pub const DEFAULT_OPENCODE_MODEL: &str = "opencode-go/subq-savant-1.4-free";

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
    /// Spawn the signed-in Claude Code CLI; no API key is stored here.
    ClaudeCode,
    /// Spawn the signed-in OpenCode CLI; no API key is stored here.
    OpenCode,
    /// Spawn the signed-in Antigravity (`agy`) CLI; no API key is stored here.
    Antigravity,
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
fn default_opencode_model() -> String {
    DEFAULT_OPENCODE_MODEL.to_string()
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
    /// Optional override for the `claude` binary; empty means resolve on PATH.
    #[serde(default)]
    pub claude_cli_path: String,
    /// Optional Claude Code model; empty uses the CLI's own default.
    #[serde(default)]
    pub claude_model: String,
    /// Optional override for the `opencode` binary; empty means resolve on PATH.
    #[serde(default)]
    pub opencode_cli_path: String,
    /// OpenCode model slug (`provider/model`).
    #[serde(default = "default_opencode_model")]
    pub opencode_model: String,
    /// Optional override for the `agy` binary; empty means resolve on PATH.
    #[serde(default)]
    pub antigravity_cli_path: String,
    /// Optional Antigravity model; empty uses the CLI's own default.
    #[serde(default)]
    pub antigravity_model: String,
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
            claude_cli_path: String::new(),
            claude_model: String::new(),
            opencode_cli_path: String::new(),
            opencode_model: default_opencode_model(),
            antigravity_cli_path: String::new(),
            antigravity_model: String::new(),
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
            // CLI providers never send an HTTP request.
            AiProvider::ClaudeCode | AiProvider::OpenCode | AiProvider::Antigravity => {
                String::new()
            }
        }
    }

    /// The model name to send in the request body for the active provider.
    pub fn request_model(&self) -> String {
        match self.provider {
            AiProvider::OpenRouter => self.model.trim().to_string(),
            AiProvider::GoogleAiStudio => self.gemini_model.trim().to_string(),
            AiProvider::Ollama => self.ollama_model.trim().to_string(),
            AiProvider::ClaudeCode => self.claude_model.trim().to_string(),
            AiProvider::OpenCode => self.opencode_model.trim().to_string(),
            AiProvider::Antigravity => self.antigravity_model.trim().to_string(),
        }
    }

    /// Configured binary override for a CLI provider (empty resolves on PATH).
    pub fn cli_path(&self, kind: CliKind) -> &str {
        match kind {
            CliKind::ClaudeCode => &self.claude_cli_path,
            CliKind::OpenCode => &self.opencode_cli_path,
            CliKind::Antigravity => &self.antigravity_cli_path,
        }
    }

    /// Configured model for a CLI provider (empty uses the CLI's default).
    pub fn cli_model(&self, kind: CliKind) -> &str {
        match kind {
            CliKind::ClaudeCode => &self.claude_model,
            CliKind::OpenCode => &self.opencode_model,
            CliKind::Antigravity => &self.antigravity_model,
        }
    }

    /// `Some(message)` if the active provider isn't usable yet (missing key /
    /// model), suitable for showing to the user; `None` when ready to send.
    pub fn readiness_error(&self) -> Option<String> {
        if let Some(kind) = CliKind::from_provider(self.provider) {
            return cli_agent::resolve_binary(kind, self.cli_path(kind))
                .is_none()
                .then(|| {
                    format!(
                        "{} CLI not found. Install it or set its path in settings (⚙).",
                        kind.label()
                    )
                });
        }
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
            AiProvider::ClaudeCode => "Claude Code",
            AiProvider::OpenCode => "OpenCode",
            AiProvider::Antigravity => "Antigravity",
        };
        let is_cli = CliKind::from_provider(self.provider).is_some();
        let message = match code {
            401 | 403 if is_cli => format!("Unauthorized ({code}): sign in again with the {provider} CLI."),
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
            // CLI providers are dispatched before any HTTP request is built.
            AiProvider::ClaudeCode | AiProvider::OpenCode | AiProvider::Antigravity => {}
        }
        req
    }
}

fn system_prompt() -> &'static str {
    concat!(
        "You are an expert sound designer embedded in a triple-oscillator subtractive synthesizer. ",
        "Each of the 3 oscillators has a waveform, frequency, detune, phase, gain, octave, and unison ",
        "controls; there is a multimode filter (cutoff/resonance/drive), an ADSR amplitude envelope, ",
        "a separate ADSR filter envelope whose depth is set by filter_env_amount (in octaves), and a ",
        "master effects chain: distortion, flanger, chorus, delay, and reverb, each exposed as ",
        "fx_<effect>_* parameters with an fx_*_on switch (all effects are bypassed by default).\n\n",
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

const NETWORK_TIMEOUT: Duration = Duration::from_secs(60);
pub(crate) const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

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
    if CliKind::from_provider(cfg.provider).is_some() {
        return cli_agent::complete(cfg, body, ticket).await;
    }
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

/// Everything one conversation turn needs from its caller.
pub struct ConversationContext<'a> {
    pub proxy: &'a mut ContextProxy,
    pub params: &'a SineParams,
    pub cfg: &'a AiConfig,
    pub ticket: JobTicket,
    pub client: &'a reqwest::Client,
    pub locked: Vec<String>,
}

/// Run a full request/response exchange, executing any tool calls in-plugin and
/// looping until the model returns a plain-text reply. Current operations emit
/// an identified success/error completion; cancelled or obsolete work exits
/// quietly and cannot clear a newer operation's state.
pub async fn run_conversation(ctx: ConversationContext<'_>, convo: Vec<(Role, String)>) {
    let ConversationContext {
        proxy,
        params,
        cfg,
        ticket,
        client,
        locked,
    } = ctx;
    // Seed the conversation: system prompt + the visible chat history (skip the
    // tool log lines, which aren't part of the model-visible turn structure).
    let mut messages: Vec<Value> = Vec::with_capacity(convo.len() + 1);
    messages.push(json!({ "role": "system", "content": system_prompt() }));
    for (role, text) in convo.iter().filter(|(r, _)| *r != Role::Tool) {
        messages.push(json!({ "role": role_str(*role), "content": text }));
    }

    let executor =
        tools::ToolExecutor::new(params, &ticket, tools::CommandTarget::Chat).with_locked(locked);
    let options = RoundOptions {
        client,
        cfg,
        limit: MAX_ROUNDS,
    };
    let reply = match run_tool_rounds(options, &ticket, proxy, executor, messages).await {
        Ok(Completion::Reply(text)) if text.trim().is_empty() => "Done.".into(),
        Ok(Completion::Reply(text)) => text,
        Ok(Completion::RoundLimit) => {
            "Stopped after too many tool calls — try a more specific request.".into()
        }
        Err(error) if ticket.is_current() => error,
        Ok(Completion::Cancelled) | Err(_) => return,
    };
    let _ = proxy.emit(ChatEvent::Receive(ticket, reply));
}

pub(crate) enum Completion {
    Reply(String),
    RoundLimit,
    Cancelled,
}

/// Provider and loop settings shared by every tool round in one turn.
pub(crate) struct RoundOptions<'a> {
    pub client: &'a reqwest::Client,
    pub cfg: &'a AiConfig,
    pub limit: usize,
}

pub(crate) async fn run_tool_rounds(
    options: RoundOptions<'_>,
    ticket: &JobTicket,
    proxy: &mut ContextProxy,
    mut executor: tools::ToolExecutor<'_>,
    mut messages: Vec<Value>,
) -> Result<Completion, String> {
    let RoundOptions { client, cfg, limit } = options;
    let model = cfg.request_model();
    for _ in 0..limit {
        if !ticket.is_current() {
            return Ok(Completion::Cancelled);
        }
        let body = json!({
            "model": model,
            "messages": messages,
            "tools": tools::tool_schema(),
            "temperature": cfg.temperature,
        });
        let payload = request_response(client, cfg, &body, ticket).await?;
        let message = &payload["choices"][0]["message"];
        let calls = message["tool_calls"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        if calls.is_empty() {
            return Ok(Completion::Reply(
                message["content"].as_str().unwrap_or_default().to_owned(),
            ));
        }
        if !ticket.is_current() {
            return Ok(Completion::Cancelled);
        }
        // Echo the complete assistant turn, including opaque provider metadata.
        messages.push(message.clone());
        for call in calls {
            let function = &call["function"];
            let result = match tools::parse_arguments(&function["arguments"]) {
                Ok(args) => {
                    executor
                        .dispatch(proxy, function["name"].as_str().unwrap_or_default(), &args)
                        .await
                }
                Err(error) => tools::CommandOutcome::Failed(error).value(),
            };
            if !ticket.is_current() {
                return Ok(Completion::Cancelled);
            }
            messages.push(json!({
                "role": "tool",
                "tool_call_id": call["id"],
                "content": result.to_string(),
            }));
        }
    }
    Ok(Completion::RoundLimit)
}

#[cfg(test)]
#[path = "llm_tests.rs"]
mod tests;
