//! Prompt rendering and answer parsing for [`super::cli_agent`].

use serde_json::{Value, json};

use super::{ANSWER_INSTRUCTION, CliKind};

/// Render an OpenAI-shaped request body into a single text prompt.
pub fn render_prompt(body: &Value) -> String {
    let mut prompt = String::from(ANSWER_INSTRUCTION);
    render_tools(&mut prompt, body);
    prompt.push_str("Conversation:\n");
    render_messages(&mut prompt, body);
    prompt
}

fn render_tools(prompt: &mut String, body: &Value) {
    let tools = body
        .get("tools")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    if tools.is_empty() {
        return;
    }
    prompt.push_str("Available tools:\n");
    for tool in tools {
        let function = tool.get("function").unwrap_or(tool);
        let Some(name) = function.get("name").and_then(Value::as_str) else {
            continue;
        };
        prompt.push_str("- ");
        prompt.push_str(name);
        if let Some(description) = function.get("description").and_then(Value::as_str) {
            prompt.push_str(": ");
            prompt.push_str(description);
        }
        if let Some(parameters) = function.get("parameters") {
            prompt.push_str("\n  parameters: ");
            prompt.push_str(&parameters.to_string());
        }
        prompt.push('\n');
    }
    prompt.push('\n');
}

fn render_messages(prompt: &mut String, body: &Value) {
    for message in body
        .get("messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        render_message(prompt, message);
    }
}

fn render_message(prompt: &mut String, message: &Value) {
    let role = message
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("user");
    prompt.push('[');
    prompt.push_str(role);
    prompt.push_str("] ");
    if let Some(content) = message.get("content").and_then(Value::as_str) {
        prompt.push_str(content);
    }
    for call in message
        .get("tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let function = call.get("function").unwrap_or(call);
        prompt.push_str("\n(tool call) ");
        prompt.push_str(function.get("name").and_then(Value::as_str).unwrap_or(""));
        prompt.push(' ');
        // Arguments are usually an already-serialized JSON string.
        match function.get("arguments") {
            Some(Value::String(raw)) => prompt.push_str(raw),
            Some(arguments) => prompt.push_str(&arguments.to_string()),
            None => prompt.push_str("{}"),
        }
    }
    if let Some(id) = message.get("tool_call_id").and_then(Value::as_str) {
        prompt.push_str(" (result for ");
        prompt.push_str(id);
        prompt.push(')');
    }
    prompt.push('\n');
}

/// Extract the first balanced JSON object from free-form text.
///
/// Scans for `{` and tracks brace depth while ignoring braces inside JSON
/// strings, so markdown fences or NDJSON log lines around the answer are fine.
pub fn extract_json_object(text: &str) -> Option<Value> {
    let bytes = text.as_bytes();
    for start in (0..bytes.len()).filter(|index| bytes[*index] == b'{') {
        if let Some(value) = balanced_object_at(bytes, start) {
            return Some(value);
        }
    }
    None
}

fn balanced_object_at(bytes: &[u8], start: usize) -> Option<Value> {
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (index, byte) in bytes.iter().enumerate().skip(start) {
        if in_string {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let value: Value = serde_json::from_slice(&bytes[start..=index]).ok()?;
                    return value.is_object().then_some(value);
                }
            }
            _ => {}
        }
    }
    None
}

/// Parse a CLI's stdout into the `{reply, tool_calls}` answer object.
///
/// Claude Code and Antigravity print one JSON envelope (`structured_output`,
/// `result` or `response`); OpenCode prints NDJSON events whose text parts are
/// concatenated before extracting the answer.
pub fn parse_answer(kind: CliKind, stdout: &str) -> Option<Value> {
    match kind {
        CliKind::ClaudeCode | CliKind::Antigravity => answer_from_envelope(stdout),
        CliKind::OpenCode => {
            let text = opencode_text(stdout);
            let text = if text.trim().is_empty() {
                stdout
            } else {
                &text
            };
            extract_json_object(text)
        }
    }
}

fn answer_from_envelope(stdout: &str) -> Option<Value> {
    let envelope = extract_json_object(stdout)
        .or_else(|| serde_json::from_str::<Value>(stdout.trim()).ok())?;
    for key in ["structured_output", "result", "response"] {
        match envelope.get(key) {
            Some(Value::String(text)) => {
                if let Some(answer) = extract_json_object(text) {
                    return Some(answer);
                }
            }
            Some(value @ Value::Object(_)) => return Some(value.clone()),
            _ => {}
        }
    }
    (envelope.get("reply").is_some() || envelope.get("tool_calls").is_some()).then_some(envelope)
}

fn opencode_text(stdout: &str) -> String {
    let mut text = String::new();
    for line in stdout.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line.trim()) else {
            continue;
        };
        let piece = event
            .get("part")
            .and_then(|part| part.get("text"))
            .and_then(Value::as_str)
            .or_else(|| event.get("text").and_then(Value::as_str));
        if let Some(piece) = piece {
            text.push_str(piece);
        }
    }
    text
}

/// Translate a CLI answer into an OpenAI chat-completions payload.
pub fn to_chat_payload(answer: &Value) -> Value {
    let reply = answer
        .get("reply")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let tool_calls: Vec<Value> = answer
        .get("tool_calls")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, call)| tool_call_payload(index, call))
        .collect();
    let content = if reply.is_empty() && !tool_calls.is_empty() {
        Value::Null
    } else {
        Value::String(reply.to_string())
    };
    json!({
        "choices": [{
            "message": {
                "role": "assistant",
                "content": content,
                "tool_calls": tool_calls,
            }
        }]
    })
}

fn tool_call_payload(index: usize, call: &Value) -> Option<Value> {
    let name = call
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())?;
    let arguments = match call.get("arguments").cloned().unwrap_or_else(|| json!({})) {
        Value::String(raw) => raw,
        other => other.to_string(),
    };
    Some(json!({
        "id": format!("call_{index}"),
        "type": "function",
        "function": { "name": name, "arguments": arguments },
    }))
}
