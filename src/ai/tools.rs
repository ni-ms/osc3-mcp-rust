//! Tool definitions exposed to the model (as OpenAI-style `tools`) and the
//! in-plugin dispatcher that executes a tool call.

use crate::SineParams;
use crate::ai::{bridge, preset};
use crate::jobs::JobTicket;
use crate::parameter_access::{CATALOG, ParameterKind, ParameterWrite};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use vizia_plug::vizia::prelude::*;
use vizia_plug::widgets::RawParamEvent;

use super::chat_ui::ChatEvent;
use crate::audio_copy::ui::AudioCopyEvent;

/// The tool schema sent to OpenRouter under `tools: [{ type: "function", ... }]`
/// (the OpenAI function-calling format).
pub fn tool_schema() -> Value {
    let params = SineParams::default();
    let parameter_names: Vec<_> = CATALOG.iter().map(|entry| entry.name).collect();
    let set_description = parameter_description(&params);
    json!([
        {
            "type": "function",
            "function": {
                "name": "get_state",
                "description": "Return the current value of every synth parameter as JSON. Call this first when asked to tweak or describe the current sound.",
                "parameters": { "type": "object", "properties": {} }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "set_parameter",
                "description": set_description,
                "parameters": {
                    "type": "object",
                    "properties": {
                        "parameter": { "type": "string", "enum": parameter_names, "description": "Exact parameter name, e.g. 'filter_cutoff'." },
                        "value": { "type": "string", "description": "Value: a waveform/mode name for those params, otherwise a number." }
                    },
                    "required": ["parameter", "value"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "save_preset",
                "description": "Save the current sound as a named preset file on disk.",
                "parameters": {
                    "type": "object",
                    "properties": { "name": { "type": "string", "description": "Preset name." } },
                    "required": ["name"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "load_preset",
                "description": "Load a saved preset by name, applying all of its parameters.",
                "parameters": {
                    "type": "object",
                    "properties": { "name": { "type": "string", "description": "Preset name (see list_presets)." } },
                    "required": ["name"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "list_presets",
                "description": "List the names of all saved presets.",
                "parameters": { "type": "object", "properties": {} }
            }
        }
    ])
}

/// Tool units describe plain synth values, rather than UI display conversions.
/// Numeric bounds come from the same host parameters that clamp and normalize
/// writes; the catalog supplies names, enum vocabulary and musical meaning.
fn parameter_description(params: &SineParams) -> String {
    let mut description = String::from(
        "Set one synth parameter. Call repeatedly to design a sound. Valid names and plain-value ranges:\n",
    );
    for entry in &CATALOG {
        let metadata = entry.metadata(params);
        let range = match metadata.kind {
            ParameterKind::Float => format!(
                "{}..{} {}",
                metadata.min.expect("float minimum") as f32,
                metadata.max.expect("float maximum") as f32,
                entry.unit,
            ),
            ParameterKind::Integer => format!(
                "{:.0}..{:.0} {}",
                metadata.min.expect("integer minimum"),
                metadata.max.expect("integer maximum"),
                entry.unit,
            ),
            ParameterKind::Waveform | ParameterKind::FilterMode => metadata.choices.join("|"),
        };
        description.push_str(&format!(
            "  {} ({}): {}; default {}",
            entry.name,
            range.trim(),
            entry.description,
            metadata.default,
        ));
        if !metadata.aliases.is_empty() {
            let aliases: Vec<_> = metadata
                .aliases
                .iter()
                .map(|(alias, canonical)| format!("{alias}={canonical}"))
                .collect();
            description.push_str(&format!("; aliases: {}", aliases.join(", ")));
        }
        description.push('\n');
    }
    description.push_str(
        "For a classic filter sweep set a positive filter_env_amount and a slow filter_attack.",
    );
    description
}

/// This is a control-side observation deadline, not a host scheduling promise.
const APPLICATION_TIMEOUT: Duration = Duration::from_secs(2);
const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Clone, Copy)]
pub enum CommandTarget {
    Chat,
    AudioCopy,
}

impl CommandTarget {
    fn emit_command(
        self,
        proxy: &mut ContextProxy,
        request: Arc<CommandRequest>,
    ) -> Result<(), String> {
        let result = match self {
            Self::Chat => proxy.emit(ChatEvent::Command(request)),
            Self::AudioCopy => proxy.emit(AudioCopyEvent::Command(request)),
        };
        result.map_err(|_| "editor command delivery failed".to_string())
    }

    fn log(self, proxy: &mut ContextProxy, ticket: &JobTicket, text: String) {
        if !ticket.is_current() {
            return;
        }
        let _ = match self {
            Self::Chat => proxy.emit(ChatEvent::ToolLog(ticket.clone(), text)),
            Self::AudioCopy => proxy.emit(AudioCopyEvent::Status(ticket.clone(), text)),
        };
    }
}

#[derive(Debug, PartialEq)]
pub enum CommandOutcome {
    Queued,
    Applied,
    Failed(String),
    TimedOut(String),
    Cancelled,
}

impl CommandOutcome {
    pub fn value(&self) -> Value {
        match self {
            Self::Queued => json!({"status":"queued"}),
            Self::Applied => {
                json!({"status":"applied", "confirmation":"observed_parameter_values"})
            }
            Self::Failed(error) => json!({"status":"failed", "error":error}),
            Self::TimedOut(error) => json!({"status":"timed_out", "error":error}),
            Self::Cancelled => {
                json!({"status":"cancelled", "error":"operation is no longer current"})
            }
        }
    }
}

/// A bounded, identified batch. UI handling acknowledges *queueing* only;
/// the worker separately observes live parameter values before reporting apply.
pub struct CommandRequest {
    pub ticket: JobTicket,
    writes: Vec<ParameterWrite>,
    deadline: Instant,
    reply: Mutex<Option<oneshot::Sender<CommandOutcome>>>,
}

impl CommandRequest {
    pub(crate) fn new(
        ticket: &JobTicket,
        writes: Vec<ParameterWrite>,
    ) -> (Arc<Self>, oneshot::Receiver<CommandOutcome>) {
        let (reply, receiver) = oneshot::channel();
        (
            Arc::new(Self {
                ticket: ticket.clone(),
                writes,
                deadline: Instant::now() + APPLICATION_TIMEOUT,
                reply: Mutex::new(Some(reply)),
            }),
            receiver,
        )
    }

    pub fn handle_ui(&self, cx: &mut EventContext, params: &SineParams) {
        self.execute(params, |event| cx.emit(event));
    }

    /// The callback is the existing GUI/host gesture route. It is invoked only
    /// after identity, deadline and every member of the batch are validated.
    pub fn execute(&self, params: &SineParams, mut emit: impl FnMut(RawParamEvent)) {
        let Some(reply) = self.reply.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        // If dispatch timed out before UI delivery, do not apply it later.
        if reply.is_closed() {
            return;
        }
        let outcome = self
            .ticket
            .with_current(|| {
                if Instant::now() >= self.deadline {
                    return CommandOutcome::TimedOut("editor command deadline expired".into());
                }
                let writes: Result<Vec<_>, _> = self
                    .writes
                    .iter()
                    .map(|write| ParameterWrite::new(params, write.name(), write.value()))
                    .collect();
                let writes = match writes {
                    Ok(writes) => writes,
                    Err(error) => return CommandOutcome::Failed(error),
                };
                for write in writes {
                    // Every write was just validated against this parameter owner.
                    if let Err(error) = write.emit(params, &mut emit) {
                        return CommandOutcome::Failed(error);
                    }
                }
                CommandOutcome::Queued
            })
            .unwrap_or(CommandOutcome::Cancelled);
        let _ = reply.send(outcome);
    }

    pub fn reject(&self) {
        if let Some(reply) = self.reply.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = reply.send(CommandOutcome::Cancelled);
        }
    }
}

/// Parse the tool-call payload without replacing malformed data with defaults.
pub fn parse_arguments(raw: &Value) -> Result<Value, String> {
    let parsed = match raw {
        Value::String(text) => serde_json::from_str(text)
            .map_err(|error| format!("invalid tool argument JSON: {error}"))?,
        Value::Object(_) => raw.clone(),
        _ => return Err("tool arguments must be a JSON object".into()),
    };
    if !parsed.is_object() {
        return Err("tool arguments must be a JSON object".into());
    }
    Ok(parsed)
}

#[derive(Debug)]
enum ToolCommand {
    GetState,
    SetParameter { parameter: String, value: Value },
    SavePreset(String),
    LoadPreset(String),
    ListPresets,
}

impl ToolCommand {
    fn parse(name: &str, args: &Value) -> Result<Self, String> {
        let object = args.as_object().ok_or("tool arguments must be an object")?;
        let required: &[&str] = match name {
            "get_state" | "list_presets" => &[],
            "set_parameter" => &["parameter", "value"],
            "save_preset" | "load_preset" => &["name"],
            _ => return Err(format!("unknown tool '{name}'")),
        };
        if object.keys().any(|key| !required.contains(&key.as_str())) {
            return Err(format!("unexpected argument for '{name}'"));
        }
        for field in required {
            if !object.contains_key(*field) {
                return Err(format!("{name} requires '{field}'"));
            }
        }
        let nonempty_string = |field: &str| -> Result<String, String> {
            let value = object[field]
                .as_str()
                .ok_or_else(|| format!("'{field}' must be a string"))?;
            if value.trim().is_empty() || value.len() > 512 {
                return Err(format!("'{field}' must be nonempty and at most 512 bytes"));
            }
            Ok(value.to_string())
        };
        match name {
            "get_state" => Ok(Self::GetState),
            "list_presets" => Ok(Self::ListPresets),
            "set_parameter" => Ok(Self::SetParameter {
                parameter: nonempty_string("parameter")?,
                value: object["value"].clone(),
            }),
            "save_preset" => Ok(Self::SavePreset(nonempty_string("name")?)),
            "load_preset" => Ok(Self::LoadPreset(nonempty_string("name")?)),
            _ => unreachable!(),
        }
    }
}

/// Poll cancellation while preserving the same pending future. A timeout drops
/// it, cancelling request/header/body waits rather than leaving detached work.
pub(crate) async fn bounded<T>(
    ticket: &JobTicket,
    limit: Duration,
    future: impl std::future::Future<Output = T>,
) -> Result<T, CommandOutcome> {
    let deadline = Instant::now() + limit;
    let mut future = std::pin::pin!(future);
    loop {
        if !ticket.is_current() {
            return Err(CommandOutcome::Cancelled);
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(CommandOutcome::TimedOut(
                "operation deadline expired".into(),
            ));
        }
        if let Ok(value) = tokio::time::timeout(remaining.min(POLL_INTERVAL), future.as_mut()).await
        {
            return if ticket.is_current() {
                Ok(value)
            } else {
                Err(CommandOutcome::Cancelled)
            };
        }
    }
}

async fn apply_writes(
    proxy: &mut ContextProxy,
    params: &SineParams,
    writes: Vec<ParameterWrite>,
    ticket: &JobTicket,
    target: CommandTarget,
) -> CommandOutcome {
    let observed_writes = writes.clone();
    apply_writes_observed(proxy, params, writes, ticket, target, || {
        observed_writes.iter().all(|write| write.is_applied(params))
    })
    .await
}

async fn apply_writes_observed(
    proxy: &mut ContextProxy,
    _params: &SineParams,
    writes: Vec<ParameterWrite>,
    ticket: &JobTicket,
    target: CommandTarget,
    observed: impl Fn() -> bool,
) -> CommandOutcome {
    if !ticket.is_current() {
        return CommandOutcome::Cancelled;
    }
    let (request, receiver) = CommandRequest::new(ticket, writes);
    if let Err(error) = target.emit_command(proxy, request) {
        return CommandOutcome::Failed(error);
    }
    match bounded(ticket, APPLICATION_TIMEOUT, receiver).await {
        Ok(Ok(CommandOutcome::Queued)) => (),
        Ok(Ok(outcome)) => return outcome,
        Ok(Err(_)) => {
            return CommandOutcome::Failed("editor closed before command acknowledgement".into());
        }
        Err(outcome) => return outcome,
    }
    match bounded(ticket, APPLICATION_TIMEOUT, async {
        loop {
            if observed() {
                return;
            }
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    }).await {
        Ok(()) => CommandOutcome::Applied,
        Err(CommandOutcome::TimedOut(_)) => CommandOutcome::TimedOut(
            "host parameter application was queued but not observed; dependent reads/saves were blocked".into()
        ),
        Err(outcome) => outcome,
    }
}

pub async fn apply_preset(
    proxy: &mut ContextProxy,
    params: &SineParams,
    data: &preset::PresetData,
    ticket: &JobTicket,
    target: CommandTarget,
) -> Value {
    let writes = match data.writes(params) {
        Ok(writes) => writes,
        Err(error) => return CommandOutcome::Failed(error).value(),
    };
    apply_writes(proxy, params, writes, ticket, target)
        .await
        .value()
}

/// Keeps write/read/save ordering across all tool rounds of one operation.
/// An unresolved write blocks later dependent commands instead of returning an
/// obsolete state or saving the patch that happened to precede the request.
pub struct ToolExecutor<'a> {
    params: &'a SineParams,
    ticket: &'a JobTicket,
    target: CommandTarget,
    unresolved: bool,
    presets_dir: Option<std::path::PathBuf>,
    #[cfg(test)]
    observe: Option<Arc<dyn Fn() -> preset::PresetData + Send + Sync>>,
}

impl<'a> ToolExecutor<'a> {
    pub fn new(params: &'a SineParams, ticket: &'a JobTicket, target: CommandTarget) -> Self {
        Self {
            params,
            ticket,
            target,
            unresolved: false,
            presets_dir: None,
            #[cfg(test)]
            observe: None,
        }
    }

    fn read_state(&self) -> Value {
        #[cfg(test)]
        if let Some(observe) = &self.observe {
            return serde_json::to_value(observe()).unwrap();
        }
        bridge::read_state(self.params)
    }

    fn save_state(&self, name: &str) -> Result<std::path::PathBuf, String> {
        #[cfg(test)]
        if let Some(observe) = &self.observe {
            let mut data = observe();
            data.name = name.to_string();
            let dir = self.presets_dir.clone().unwrap_or_else(preset::presets_dir);
            return preset::save_snapshot_in(&dir, &data);
        }
        match &self.presets_dir {
            Some(dir) => preset::save_in(dir, self.params, name),
            None => preset::save(self.params, name),
        }
    }

    async fn apply(&self, proxy: &mut ContextProxy, writes: Vec<ParameterWrite>) -> CommandOutcome {
        #[cfg(test)]
        if let Some(observe) = &self.observe {
            let expected = writes.clone();
            return apply_writes_observed(
                proxy,
                self.params,
                writes,
                self.ticket,
                self.target,
                || {
                    let state = serde_json::to_value(observe()).unwrap();
                    expected
                        .iter()
                        .all(|write| write.matches_value(self.params, &state[write.name()]))
                },
            )
            .await;
        }
        apply_writes(proxy, self.params, writes, self.ticket, self.target).await
    }

    pub async fn dispatch(&mut self, proxy: &mut ContextProxy, name: &str, args: &Value) -> Value {
        let command = match ToolCommand::parse(name, args) {
            Ok(command) => command,
            Err(error) => return CommandOutcome::Failed(error).value(),
        };
        if !self.ticket.is_current() {
            return CommandOutcome::Cancelled.value();
        }
        if self.unresolved && !matches!(command, ToolCommand::ListPresets) {
            return CommandOutcome::Failed(
                "an earlier write was not confirmed; restart after checking the host state".into(),
            )
            .value();
        }
        match command {
            ToolCommand::GetState => self
                .ticket
                .with_current(|| self.read_state())
                .unwrap_or_else(|| CommandOutcome::Cancelled.value()),
            ToolCommand::ListPresets => self
                .ticket
                .with_current(|| {
                    json!({"presets":match &self.presets_dir {
                        Some(dir) => preset::list_in(dir), None => preset::list(),
                    }})
                })
                .unwrap_or_else(|| CommandOutcome::Cancelled.value()),
            ToolCommand::SavePreset(name) => {
                let result = self.ticket.with_current(|| self.save_state(&name));
                match result {
                    Some(Ok(_)) => {
                        self.target
                            .log(proxy, self.ticket, format!("💾 saved preset '{name}'"));
                        json!({"status":"saved", "name":name})
                    }
                    Some(Err(error)) => CommandOutcome::Failed(error).value(),
                    None => CommandOutcome::Cancelled.value(),
                }
            }
            ToolCommand::SetParameter { parameter, value } => {
                let write = match ParameterWrite::new(self.params, &parameter, &value) {
                    Ok(write) => write,
                    Err(error) => return CommandOutcome::Failed(error).value(),
                };
                let outcome = self.apply(proxy, vec![write]).await;
                self.unresolved = matches!(outcome, CommandOutcome::TimedOut(_));
                if outcome == CommandOutcome::Applied {
                    self.target
                        .log(proxy, self.ticket, format!("🎛 {parameter} → {value}"));
                }
                let mut result = outcome.value();
                result["parameter"] = Value::String(parameter);
                result
            }
            ToolCommand::LoadPreset(name) => {
                let data = match match &self.presets_dir {
                    Some(dir) => preset::load_in(dir, &name),
                    None => preset::load(&name),
                } {
                    Ok(data) => data,
                    Err(error) => return CommandOutcome::Failed(error).value(),
                };
                let writes = match data.writes(self.params) {
                    Ok(writes) => writes,
                    Err(error) => return CommandOutcome::Failed(error).value(),
                };
                let outcome = self.apply(proxy, writes).await;
                self.unresolved = matches!(outcome, CommandOutcome::TimedOut(_));
                if outcome == CommandOutcome::Applied {
                    self.target
                        .log(proxy, self.ticket, format!("📂 loaded preset '{name}'"));
                }
                let mut result = outcome.value();
                result["name"] = Value::String(name);
                result
            }
        }
    }
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
