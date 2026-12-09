//! Tool definitions exposed to the model (as OpenAI-style `tools`) and the
//! in-plugin dispatcher that executes a tool call.

use crate::SineParams;
use crate::ai::{bridge, preset};
use crate::jobs::JobTicket;
use crate::parameter_access::ParameterWrite;
use serde_json::{Value, json};
#[cfg(test)]
use std::sync::Arc;
use std::time::{Duration, Instant};
use vizia_plug::vizia::prelude::*;

#[path = "tools_schema.rs"]
mod schema;
pub use schema::tool_schema;

/// This is a control-side observation deadline, not a host scheduling promise.
const APPLICATION_TIMEOUT: Duration = Duration::from_secs(2);
const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[path = "tools_command.rs"]
mod command;
pub use command::{CommandOutcome, CommandRequest, CommandTarget};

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
    apply_writes_observed(proxy, writes, ticket, target, || {
        observed_writes.iter().all(|write| write.is_applied(params))
    })
    .await
}

async fn apply_writes_observed(
    proxy: &mut ContextProxy,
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
    wait_until_observed(ticket, observed).await
}

async fn wait_until_observed(ticket: &JobTicket, observed: impl Fn() -> bool) -> CommandOutcome {
    let wait = async {
        loop {
            if observed() {
                return;
            }
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    };
    match bounded(ticket, APPLICATION_TIMEOUT, wait).await {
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
            return apply_writes_observed(proxy, writes, self.ticket, self.target, || {
                let state = serde_json::to_value(observe()).unwrap();
                expected
                    .iter()
                    .all(|write| write.matches_value(self.params, &state[write.name()]))
            })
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
            ToolCommand::GetState => self.dispatch_get_state(),
            ToolCommand::ListPresets => self.dispatch_list_presets(),
            ToolCommand::SavePreset(name) => self.dispatch_save_preset(proxy, &name),
            ToolCommand::SetParameter { parameter, value } => {
                self.dispatch_set_parameter(proxy, &parameter, &value).await
            }
            ToolCommand::LoadPreset(name) => self.dispatch_load_preset(proxy, &name).await,
        }
    }

    fn dispatch_get_state(&self) -> Value {
        self.ticket
            .with_current(|| self.read_state())
            .unwrap_or_else(|| CommandOutcome::Cancelled.value())
    }

    fn dispatch_list_presets(&self) -> Value {
        self.ticket
            .with_current(|| {
                json!({"presets":match &self.presets_dir {
                    Some(dir) => preset::list_in(dir), None => preset::list(),
                }})
            })
            .unwrap_or_else(|| CommandOutcome::Cancelled.value())
    }

    fn dispatch_save_preset(&mut self, proxy: &mut ContextProxy, name: &str) -> Value {
        match self.ticket.with_current(|| self.save_state(name)) {
            Some(Ok(_)) => {
                self.target
                    .log(proxy, self.ticket, format!("💾 saved preset '{name}'"));
                json!({"status":"saved", "name":name})
            }
            Some(Err(error)) => CommandOutcome::Failed(error).value(),
            None => CommandOutcome::Cancelled.value(),
        }
    }

    async fn dispatch_set_parameter(
        &mut self,
        proxy: &mut ContextProxy,
        parameter: &str,
        value: &Value,
    ) -> Value {
        let write = match ParameterWrite::new(self.params, parameter, value) {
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
        result["parameter"] = Value::String(parameter.to_string());
        result
    }

    async fn dispatch_load_preset(&mut self, proxy: &mut ContextProxy, name: &str) -> Value {
        let data = match match &self.presets_dir {
            Some(dir) => preset::load_in(dir, name),
            None => preset::load(name),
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
        result["name"] = Value::String(name.to_string());
        result
    }
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
