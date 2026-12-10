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

fn display_value(v: crate::parameter_access::ParameterValue) -> String {
    v.display()
}

fn explain_change(
    name: &str,
    before: crate::parameter_access::ParameterValue,
    after: crate::parameter_access::ParameterValue,
) -> &'static str {
    use crate::parameter_access::ParameterValue as V;
    let dir = match (before, after) {
        (V::Float(b), V::Float(a)) => {
            if (a - b).abs() < 1.0e-6 {
                0
            } else if a > b {
                1
            } else {
                -1
            }
        }
        (V::Int(b), V::Int(a)) => {
            if a == b {
                0
            } else if a > b {
                1
            } else {
                -1
            }
        }
        (V::Bool(b), V::Bool(a)) => {
            if a == b {
                0
            } else if a {
                1
            } else {
                -1
            }
        }
        _ => 0,
    };
    match (name, dir) {
        (_, 0) => "no effective change",
        ("filter_cutoff", 1) => "opened filter for a brighter sound",
        ("filter_cutoff", -1) => "lowered filter for a darker sound",
        ("filter_resonance", 1) => "increased resonance for more emphasis",
        ("filter_resonance", -1) => "reduced resonance for a smoother tone",
        ("filter_drive", 1) => "added filter drive for more edge",
        ("filter_drive", -1) => "reduced drive for a cleaner tone",
        ("filter_env_amount", 1) => "more filter-envelope movement",
        ("filter_env_amount", -1) => "less filter-envelope movement",
        ("attack", 1) | ("filter_attack", 1) => "slower attack for a softer onset",
        ("attack", -1) | ("filter_attack", -1) => "faster attack for a snappier hit",
        ("decay", 1) | ("filter_decay", 1) => "longer decay",
        ("decay", -1) | ("filter_decay", -1) => "shorter decay",
        ("sustain", 1) | ("filter_sustain", 1) => "higher sustain level",
        ("sustain", -1) | ("filter_sustain", -1) => "lower sustain level",
        ("release", 1) | ("filter_release", 1) => "longer release tail",
        ("release", -1) | ("filter_release", -1) => "shorter release tail",
        (n, 1) if n.contains("gain") || n.contains("volume") => "increased level",
        (n, -1) if n.contains("gain") || n.contains("volume") => "decreased level",
        (n, 1) if n.contains("detune") => "increased detune for more width/movement",
        (n, -1) if n.contains("detune") => "reduced detune for a tighter sound",
        (n, 1) if n.contains("unison_voices") => "more unison voices for thickness",
        (n, -1) if n.contains("unison_voices") => "fewer unison voices for a tighter sound",
        (n, 1) if n.contains("unison_blend") => "more unison blend",
        (n, -1) if n.contains("unison_blend") => "less unison blend",
        (n, 1) if n.ends_with("_mix") => "increased effect mix",
        (n, -1) if n.ends_with("_mix") => "decreased effect mix",
        (n, 1) if n.ends_with("_on") => "enabled effect",
        (n, -1) if n.ends_with("_on") => "disabled effect",
        (n, 1) if n.contains("feedback") || n.contains("_fb") => "increased feedback",
        (n, -1) if n.contains("feedback") || n.contains("_fb") => "reduced feedback",
        (n, 1) if n.contains("rate") => "faster modulation rate",
        (n, -1) if n.contains("rate") => "slower modulation rate",
        (n, 1) if n.contains("depth") => "deeper modulation",
        (n, -1) if n.contains("depth") => "shallower modulation",
        (n, _) if n.contains("waveform") || n.contains("mode") => "changed timbre character",
        (n, 1) if n.contains("octave") => "raised octave",
        (n, -1) if n.contains("octave") => "lowered octave",
        (_, 1) => "increased value",
        (_, -1) => "decreased value",
        _ => "updated value",
    }
}

fn diff_line(
    name: &str,
    before: crate::parameter_access::ParameterValue,
    after: crate::parameter_access::ParameterValue,
) -> String {
    let why = explain_change(name, before, after);
    format!(
        "{}: {} -> {} ({why})",
        name,
        display_value(before),
        display_value(after)
    )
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
    locked: std::collections::BTreeSet<String>,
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
            locked: std::collections::BTreeSet::new(),
            #[cfg(test)]
            observe: None,
        }
    }

    pub fn with_locked(mut self, locked: impl IntoIterator<Item = String>) -> Self {
        self.locked = locked.into_iter().collect();
        self
    }

    fn is_locked(&self, name: &str) -> bool {
        self.locked.contains(name)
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
        if self.is_locked(parameter) {
            let before = crate::parameter_access::ParameterId::from_name(parameter)
                .map(|id| id.read_effective(self.params));
            self.target.log(
                proxy,
                self.ticket,
                format!("🔒 {parameter} is locked; skipped"),
            );
            let mut result =
                CommandOutcome::Failed(format!("parameter '{parameter}' is locked")).value();
            result["parameter"] = Value::String(parameter.to_string());
            if let Some(before) = before {
                result["kept"] = before.to_json();
            }
            return result;
        }
        let write = match ParameterWrite::new(self.params, parameter, value) {
            Ok(write) => write,
            Err(error) => return CommandOutcome::Failed(error).value(),
        };
        let before = write.id().read_effective(self.params);
        let after = write.parsed();
        let outcome = self.apply(proxy, vec![write]).await;
        self.unresolved = matches!(outcome, CommandOutcome::TimedOut(_));
        if outcome == CommandOutcome::Applied {
            let line = diff_line(parameter, before, after);
            self.target.log(proxy, self.ticket, format!("🎛 {line}"));
        }
        let mut result = outcome.value();
        result["parameter"] = Value::String(parameter.to_string());
        result["before"] = before.to_json();
        result["after"] = after.to_json();
        result["why"] = Value::String(explain_change(parameter, before, after).to_string());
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
        let mut skipped_locked = Vec::new();
        let mut filtered = Vec::new();
        let mut diffs: Vec<String> = Vec::new();
        for write in writes {
            if self.is_locked(write.name()) {
                skipped_locked.push(write.name().to_string());
                continue;
            }
            let before = write.id().read_effective(self.params);
            let after = write.parsed();
            if before.to_json() != after.to_json() {
                diffs.push(diff_line(write.name(), before, after));
            }
            filtered.push(write);
        }
        if filtered.is_empty() {
            self.target.log(
                proxy,
                self.ticket,
                format!("🔒 preset '{name}' not applied (all changed params locked)"),
            );
            return CommandOutcome::Failed("all preset parameters are locked".into()).value();
        }
        let outcome = self.apply(proxy, filtered).await;
        self.unresolved = matches!(outcome, CommandOutcome::TimedOut(_));
        if outcome == CommandOutcome::Applied {
            self.target
                .log(proxy, self.ticket, format!("📂 loaded preset '{name}'"));
            for line in diffs.iter().take(12) {
                self.target.log(proxy, self.ticket, format!("  • {line}"));
            }
            if diffs.len() > 12 {
                self.target.log(
                    proxy,
                    self.ticket,
                    format!("  • …and {} more changes", diffs.len() - 12),
                );
            }
            if !skipped_locked.is_empty() {
                self.target.log(
                    proxy,
                    self.ticket,
                    format!("🔒 locked (kept): {}", skipped_locked.join(", ")),
                );
            }
        }
        let mut result = outcome.value();
        result["name"] = Value::String(name.to_string());
        result["changes"] = json!(diffs.len());
        result["locked_skipped"] = json!(skipped_locked);
        result
    }
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
