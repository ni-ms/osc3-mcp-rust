//! CLI-login AI providers.
//!
//! Instead of asking for an API key, these providers spawn the CLI the user is
//! already signed in to (Claude Code, OpenCode, Antigravity). Authentication
//! stays inside each vendor's own tool: we never read or copy its credential
//! files. The CLI's JSON answer is translated back into the OpenAI-shaped
//! payload the rest of the AI layer already understands.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde_json::Value;
#[cfg(test)]
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::ai::tools;
use crate::jobs::JobTicket;

use super::llm::{AiConfig, AiProvider, MAX_RESPONSE_BYTES};

/// CLI agents may think for a while, so they get a longer deadline than HTTP.
pub(crate) const CLI_TIMEOUT: Duration = Duration::from_secs(180);

/// Only the head of stderr is kept for error messages.
const STDERR_CAP: usize = 8 * 1024;

/// Common install directories a plugin host's minimal PATH may miss.
const EXTRA_BIN_DIRS: &[&str] = &[
    "~/.local/bin",
    "~/.opencode/bin",
    "/opt/homebrew/bin",
    "/usr/local/bin",
];

/// JSON schema handed to CLIs that support structured output.
pub const ANSWER_SCHEMA: &str = concat!(
    r#"{"type":"object","properties":{"reply":{"type":"string"},"#,
    r#""tool_calls":{"type":"array","items":{"type":"object","properties":{"#,
    r#""name":{"type":"string"},"arguments":{"type":"object"}},"#,
    r#""required":["name","arguments"]}}},"required":["reply","tool_calls"]}"#
);

/// Instruction appended to every CLI prompt.
const ANSWER_INSTRUCTION: &str = concat!(
    "Reply with ONLY one JSON object of the form ",
    r#"{"reply": string, "tool_calls": [{"name": string, "arguments": object}]}."#,
    " Put user-facing text in \"reply\". To call a tool, add an entry to ",
    "\"tool_calls\" using its exact name and a JSON object of arguments; ",
    "otherwise leave \"tool_calls\" empty.\n\n",
);

/// Which signed-in CLI backs a provider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliKind {
    ClaudeCode,
    OpenCode,
    Antigravity,
}

impl CliKind {
    /// The CLI for `provider`, or `None` for HTTP providers.
    pub fn from_provider(provider: AiProvider) -> Option<Self> {
        match provider {
            AiProvider::ClaudeCode => Some(Self::ClaudeCode),
            AiProvider::OpenCode => Some(Self::OpenCode),
            AiProvider::Antigravity => Some(Self::Antigravity),
            AiProvider::OpenRouter | AiProvider::Ollama | AiProvider::GoogleAiStudio => None,
        }
    }

    /// Executable name looked up on PATH.
    pub fn binary_name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude",
            Self::OpenCode => "opencode",
            Self::Antigravity => "agy",
        }
    }

    /// Human-facing provider name used in messages.
    pub fn label(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::OpenCode => "OpenCode",
            Self::Antigravity => "Antigravity",
        }
    }
}

/// Resolve a CLI binary. A non-empty override wins; otherwise search `PATH`
/// plus common install directories, since hosts often launch plugins with a
/// minimal environment.
pub fn resolve_binary(kind: CliKind, override_path: &str) -> Option<PathBuf> {
    let override_path = override_path.trim();
    if override_path.is_empty() {
        return search_paths(Path::new(kind.binary_name()));
    }
    let path = expand_tilde(override_path);
    if let Some(found) = find_executable(&path) {
        return Some(found);
    }
    if path.components().count() == 1 {
        return search_paths(&path);
    }
    // An override may also point at an install directory.
    find_executable(&path.join(kind.binary_name()))
}

/// Search `PATH` plus the common install directories for `name`.
fn search_paths(name: &Path) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    dirs.extend(EXTRA_BIN_DIRS.iter().map(|dir| expand_tilde(dir)));
    dirs.into_iter()
        .find_map(|dir| find_executable(&dir.join(name)))
}

/// Check `path` (and Windows executable suffixes) for a runnable file.
fn find_executable(path: &Path) -> Option<PathBuf> {
    let mut candidates = vec![path.to_path_buf()];
    if path.extension().is_none() {
        for suffix in ["exe", "cmd", "bat"] {
            candidates.push(path.with_extension(suffix));
        }
    }
    candidates
        .into_iter()
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn expand_tilde(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(path)
}

/// A resolved CLI invocation (program plus arguments), built without spawning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Whether the prompt is written to stdin (otherwise it is the last arg).
    pub prompt_on_stdin: bool,
}

/// The pieces needed to run one CLI turn.
#[derive(Clone, Debug)]
pub struct CliAgent {
    pub kind: CliKind,
    pub binary: PathBuf,
    pub model: String,
}

impl CliAgent {
    pub fn new(kind: CliKind, binary: PathBuf, model: &str) -> Self {
        Self {
            kind,
            binary,
            model: model.trim().to_string(),
        }
    }

    /// Build the invocation for this agent (pure; no process is spawned).
    ///
    /// Every CLI runs without write access: Claude Code with no tools at all,
    /// OpenCode with its read-only `plan` agent and Antigravity in `plan` mode.
    pub fn command_spec(&self, prompt: &str) -> CommandSpec {
        let (args, prompt_on_stdin) = match self.kind {
            CliKind::ClaudeCode => (self.claude_args(), true),
            CliKind::OpenCode => (self.opencode_args(), true),
            CliKind::Antigravity => (self.antigravity_args(prompt), false),
        };
        CommandSpec {
            program: self.binary.clone(),
            args,
            prompt_on_stdin,
        }
    }

    fn claude_args(&self) -> Vec<String> {
        let mut args = to_args(&[
            "-p",
            "--output-format",
            "json",
            "--json-schema",
            ANSWER_SCHEMA,
            "--tools",
            "",
            "--no-session-persistence",
        ]);
        push_model_arg(&mut args, "--model", &self.model);
        args
    }

    fn opencode_args(&self) -> Vec<String> {
        let mut args = to_args(&["run", "--format", "json", "--agent", "plan"]);
        push_model_arg(&mut args, "-m", &self.model);
        args
    }

    /// `agy -p` takes the prompt as its value, so it must come last.
    fn antigravity_args(&self, prompt: &str) -> Vec<String> {
        let mut args = to_args(&[
            "--output-format",
            "json",
            "--json-schema",
            ANSWER_SCHEMA,
            "--mode",
            "plan",
        ]);
        push_model_arg(&mut args, "--model", &self.model);
        args.extend(["-p".to_string(), prompt.to_string()]);
        args
    }
}

fn to_args(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

fn push_model_arg(args: &mut Vec<String>, flag: &str, model: &str) {
    if !model.is_empty() {
        args.push(flag.into());
        args.push(model.into());
    }
}

#[path = "cli_agent_parse.rs"]
mod parse;
#[cfg(test)]
pub use parse::extract_json_object;
pub use parse::{parse_answer, render_prompt, to_chat_payload};

/// Run one CLI turn for the active provider and return an OpenAI-shaped reply.
pub async fn complete(cfg: &AiConfig, body: &Value, ticket: &JobTicket) -> Result<Value, String> {
    let kind = CliKind::from_provider(cfg.provider).ok_or("not a CLI provider")?;
    let binary = resolve_binary(kind, cfg.cli_path(kind)).ok_or_else(|| {
        format!(
            "{} CLI not found. Install it or set its path in settings (⚙).",
            kind.label()
        )
    })?;
    let agent = CliAgent::new(kind, binary, cfg.cli_model(kind));
    let prompt = render_prompt(body);
    let spec = agent.command_spec(&prompt);
    match tools::bounded(ticket, CLI_TIMEOUT, run_cli(kind, &spec, &prompt)).await {
        Ok(result) => result,
        Err(tools::CommandOutcome::Cancelled) => Err("Request cancelled".into()),
        Err(_) => Err(format!(
            "{} CLI timed out after {} seconds",
            kind.label(),
            CLI_TIMEOUT.as_secs()
        )),
    }
}

async fn run_cli(kind: CliKind, spec: &CommandSpec, prompt: &str) -> Result<Value, String> {
    let mut child = tokio::process::Command::new(&spec.program)
        .args(&spec.args)
        // An empty scratch directory: the agent never sees a project tree.
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("Could not start {}: {error}", spec.program.display()))?;
    let stdin = child.stdin.take().filter(|_| spec.prompt_on_stdin);
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let write = async {
        if let Some(mut stdin) = stdin {
            stdin.write_all(prompt.as_bytes()).await?;
        }
        Ok::<(), std::io::Error>(())
    };
    let read_stdout = read_capped(stdout, MAX_RESPONSE_BYTES as u64 + 1);
    let read_stderr = read_capped(stderr, STDERR_CAP as u64);
    let (write, stdout, stderr) = tokio::join!(write, read_stdout, read_stderr);
    match write {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {}
        Err(error) => return Err(format!("Could not send the prompt to the CLI: {error}")),
    }
    let stdout = stdout.map_err(|error| format!("Could not read CLI output: {error}"))?;
    let stderr = stderr.map_err(|error| format!("Could not read CLI errors: {error}"))?;
    if stdout.len() > MAX_RESPONSE_BYTES {
        let _ = child.kill().await;
        return Err("AI response exceeded the 4 MiB limit".to_string());
    }
    let status = child
        .wait()
        .await
        .map_err(|error| format!("Could not wait for the CLI: {error}"))?;
    if !status.success() {
        let detail = String::from_utf8_lossy(&stderr)
            .chars()
            .take(300)
            .collect::<String>();
        return Err(format!("CLI exited with {status}: {detail}"));
    }
    let text = String::from_utf8_lossy(&stdout);
    let answer = parse_answer(kind, &text)
        .ok_or_else(|| format!("{} returned no JSON answer", kind.label()))?;
    Ok(to_chat_payload(&answer))
}

async fn read_capped<R>(reader: Option<R>, cap: u64) -> std::io::Result<Vec<u8>>
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut bytes = Vec::new();
    if let Some(reader) = reader {
        let mut reader = tokio::io::BufReader::new(reader).take(cap);
        reader.read_to_end(&mut bytes).await?;
    }
    Ok(bytes)
}

#[cfg(test)]
#[path = "cli_agent_tests.rs"]
mod tests;
