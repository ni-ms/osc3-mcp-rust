use super::*;
use crate::tests::support::TempDir;

#[test]
fn extracts_balanced_objects_from_wrapped_text() {
    assert_eq!(
        extract_json_object(
            r#"```json
{"reply":"hi","nested":{"a":[1,2]}}
```"#
        ),
        Some(json!({"reply":"hi","nested":{"a":[1,2]}}))
    );
    // Braces and escaped quotes inside strings do not end the object.
    assert_eq!(
        extract_json_object(r#"prefix {"reply":"a } b \" c"} suffix"#),
        Some(json!({"reply":"a } b \" c"}))
    );
    // A brace that is not valid JSON is skipped in favour of the next object.
    assert_eq!(
        extract_json_object(r#"noise {not json} then {"ok":true}"#),
        Some(json!({"ok":true}))
    );
    assert_eq!(extract_json_object("no objects here"), None);
    assert_eq!(extract_json_object("{unclosed"), None);
    assert_eq!(extract_json_object("[1,2]"), None);
}

#[test]
fn builds_claude_command_with_schema_and_optional_model() {
    let agent = CliAgent::new(CliKind::ClaudeCode, "/bin/claude".into(), " ");
    let spec = agent.command_spec("PROMPT");
    assert_eq!(spec.program, PathBuf::from("/bin/claude"));
    assert_eq!(spec.args[0], "-p");
    assert!(spec.args.contains(&"--no-session-persistence".to_string()));
    assert!(spec.args.windows(2).any(|pair| pair == ["--tools", ""]));
    assert_eq!(
        spec.args
            .iter()
            .position(|arg| arg == "--json-schema")
            .map(|index| spec.args[index + 1].as_str()),
        Some(ANSWER_SCHEMA)
    );
    assert!(!spec.args.contains(&"--model".to_string()));

    let with_model =
        CliAgent::new(CliKind::ClaudeCode, "claude".into(), "sonnet").command_spec("PROMPT");
    assert!(
        with_model
            .args
            .windows(2)
            .any(|pair| pair == ["--model", "sonnet"])
    );
}

#[test]
fn builds_antigravity_and_opencode_commands() {
    let agy =
        CliAgent::new(CliKind::Antigravity, "agy".into(), "gemini-pro").command_spec("PROMPT");
    assert_eq!(agy.args[agy.args.len() - 2..], ["-p", "PROMPT"]);
    assert!(!agy.prompt_on_stdin);
    assert!(agy.args.windows(2).any(|pair| pair == ["--mode", "plan"]));
    assert!(
        agy.args
            .windows(2)
            .any(|pair| pair == ["--output-format", "json"])
    );
    assert!(
        agy.args
            .windows(2)
            .any(|pair| pair == ["--model", "gemini-pro"])
    );
    assert!(!agy.args.contains(&"--tools".to_string()));

    let opencode = CliAgent::new(CliKind::OpenCode, "opencode".into(), "").command_spec("PROMPT");
    assert_eq!(
        opencode.args,
        ["run", "--format", "json", "--agent", "plan"]
    );
    let opencode =
        CliAgent::new(CliKind::OpenCode, "opencode".into(), "vendor/model").command_spec("PROMPT");
    assert_eq!(
        opencode.args,
        [
            "run",
            "--format",
            "json",
            "--agent",
            "plan",
            "-m",
            "vendor/model"
        ]
    );
}

#[test]
fn renders_messages_and_tool_schema_into_the_prompt() {
    let body = json!({
        "messages": [
            {"role": "system", "content": "be helpful"},
            {"role": "user", "content": "make a bass"},
            {"role": "assistant", "content": null, "tool_calls": [
                {"id": "call-1", "function": {"name": "get_state", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "call-1", "content": "{\"ok\":true}"}
        ],
        "tools": [{"type": "function", "function": {
            "name": "set_parameter", "description": "Set one parameter",
            "parameters": {"type": "object"}
        }}]
    });
    let prompt = render_prompt(&body);
    assert!(prompt.contains("[system] be helpful"));
    assert!(prompt.contains("[user] make a bass"));
    assert!(prompt.contains("set_parameter: Set one parameter"));
    assert!(prompt.contains("(tool call) get_state {}"));
    assert!(prompt.contains("(result for call-1)"));
    assert!(prompt.contains("\"tool_calls\""));
}

#[test]
fn translates_answers_into_openai_payloads() {
    let reply = to_chat_payload(&json!({"reply": "Done", "tool_calls": []}));
    assert_eq!(reply["choices"][0]["message"]["content"], "Done");
    assert_eq!(reply["choices"][0]["message"]["tool_calls"], json!([]));

    let calls = to_chat_payload(&json!({
        "reply": "",
        "tool_calls": [
            {"name": "set_parameter", "arguments": {"parameter": "filter_cutoff", "value": 900}},
            {"name": "get_state", "arguments": "{}"},
            {"name": "", "arguments": {}},
            {"arguments": {}}
        ]
    }));
    let message = &calls["choices"][0]["message"];
    assert_eq!(message["content"], Value::Null);
    let calls = message["tool_calls"].as_array().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["id"], "call_0");
    assert_eq!(calls[0]["type"], "function");
    assert_eq!(calls[0]["function"]["name"], "set_parameter");
    assert_eq!(
        serde_json::from_str::<Value>(calls[0]["function"]["arguments"].as_str().unwrap()).unwrap(),
        json!({"parameter": "filter_cutoff", "value": 900})
    );
    assert_eq!(calls[1]["id"], "call_1");
    assert_eq!(calls[1]["function"]["arguments"], "{}");
}

#[test]
fn parses_claude_and_antigravity_envelopes() {
    let direct = json!({"reply": "hi", "tool_calls": []});
    for stdout in [
        json!({"structured_output": direct}).to_string(),
        json!({"result": direct.to_string()}).to_string(),
        json!({"response": direct}).to_string(),
        direct.to_string(),
    ] {
        assert_eq!(
            parse_answer(CliKind::ClaudeCode, &stdout),
            Some(direct.clone()),
            "stdout: {stdout}"
        );
        assert_eq!(
            parse_answer(CliKind::Antigravity, &stdout),
            Some(direct.clone()),
            "stdout: {stdout}"
        );
    }
    assert_eq!(parse_answer(CliKind::ClaudeCode, "no json"), None);
}

#[test]
fn concatenates_opencode_ndjson_text_parts() {
    let stdout = [
        json!({"type": "step_start"}).to_string(),
        json!({"type": "text", "part": {"type": "text", "text": "{\"reply\":\"split "}})
            .to_string(),
        json!({"type": "text", "part": {"type": "text", "text": "answer\",\"tool_calls\":[]}"}})
            .to_string(),
        "not json".to_string(),
    ]
    .join("\n");
    assert_eq!(
        parse_answer(CliKind::OpenCode, &stdout),
        Some(json!({"reply": "split answer", "tool_calls": []}))
    );
}

#[test]
fn resolves_explicit_paths_and_reports_missing_binaries() {
    let dir = TempDir::new();
    let binary = dir.0.join("my-claude");
    std::fs::write(&binary, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert_eq!(
        resolve_binary(CliKind::ClaudeCode, binary.to_str().unwrap()),
        Some(binary.clone())
    );
    assert_eq!(
        resolve_binary(CliKind::ClaudeCode, "/definitely/not/here"),
        None
    );
}

#[test]
fn complete_reports_a_missing_cli_without_spawning() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut owner = crate::jobs::JobOwner::default();
    let ticket = owner.start(None);
    let cfg = AiConfig {
        provider: AiProvider::ClaudeCode,
        claude_cli_path: "/nonexistent/claude".into(),
        ..AiConfig::default()
    };
    let error = runtime
        .block_on(complete(&cfg, &json!({"messages": []}), &ticket))
        .unwrap_err();
    assert!(error.contains("Claude Code CLI not found"), "{error}");
    assert!(owner.start(None).is_current());
}
