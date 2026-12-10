use super::*;
use crate::tests::support::TempDir;
#[test]
fn config_defaults_and_legacy_json_are_compatible() {
    let cfg: AiConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(cfg.provider, AiProvider::OpenRouter);
    assert_eq!(cfg.model, DEFAULT_MODEL);
    assert_eq!(cfg.ollama_url, DEFAULT_OLLAMA_URL);
    assert_eq!(cfg.temperature, 0.7);
    assert!(cfg.readiness_error().is_some());
    let legacy: AiConfig =
        serde_json::from_str(r#"{"api_key":"example","model":"vendor/model"}"#).unwrap();
    assert!(legacy.readiness_error().is_none());
}
#[test]
fn config_creates_defaults_on_first_launch_and_round_trips_saved_values() {
    let dir = TempDir::new();
    let path = dir.0.join("nested/config.json");
    let mut cfg = AiConfig::load_from(&path);
    assert!(path.exists());
    cfg.provider = AiProvider::Ollama;
    cfg.ollama_model = "test-model".into();
    cfg.temperature = 0.2;
    cfg.save_to(&path).unwrap();
    let loaded = AiConfig::load_from(&path);
    assert_eq!(
        serde_json::to_value(loaded).unwrap(),
        serde_json::to_value(cfg).unwrap()
    );
}
#[test]
fn malformed_config_is_preserved_and_legacy_slug_is_repaired() {
    let dir = TempDir::new();
    let path = dir.0.join("config.json");
    std::fs::write(&path, "bad json").unwrap();
    assert_eq!(AiConfig::load_from(&path).model, DEFAULT_MODEL);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "bad json");
    std::fs::write(&path, r#"{"model":"Gemini25Flash"}"#).unwrap();
    assert_eq!(AiConfig::load_from(&path).model, DEFAULT_MODEL);
}
#[test]
fn ollama_endpoint_trims_slashes_and_uses_fallback() {
    let mut cfg = AiConfig {
        provider: AiProvider::Ollama,
        ..AiConfig::default()
    };
    for (base, expected) in [
        (
            " http://localhost:9999/// ",
            "http://localhost:9999/v1/chat/completions",
        ),
        (" ", "http://localhost:11434/v1/chat/completions"),
    ] {
        cfg.ollama_url = base.into();
        assert_eq!(cfg.chat_endpoint(), expected);
    }
    assert!(cfg.readiness_error().is_none());
    cfg.ollama_model = " ".into();
    assert!(cfg.readiness_error().is_some());
}
#[test]
fn chat_requests_post_the_payload_to_the_selected_provider_with_its_credentials() {
    let client = reqwest::Client::new();
    let mut cfg = AiConfig {
        api_key: " example-key ".into(),
        ..AiConfig::default()
    };
    let body = json!({"model": cfg.request_model(), "messages": [], "tools": tools::tool_schema()});
    let req = cfg.build_chat_request(&client, &body).build().unwrap();
    assert_eq!(req.url().as_str(), OPENROUTER_URL);
    assert_eq!(req.method(), reqwest::Method::POST);
    assert_eq!(req.headers()["authorization"], "Bearer example-key");
    assert_eq!(
        serde_json::from_slice::<Value>(req.body().unwrap().as_bytes().unwrap()).unwrap(),
        body
    );
    cfg.provider = AiProvider::Ollama;
    let req = cfg.build_chat_request(&client, &body).build().unwrap();
    assert!(!req.headers().contains_key("authorization"));
}
#[test]
fn tool_arguments_parse_objects_and_reject_malformed_input() {
    assert_eq!(
        tools::parse_arguments(&json!(r#"{"parameter":"attack","value":"0.5"}"#)).unwrap(),
        json!({"parameter":"attack","value":"0.5"})
    );
    assert_eq!(
        tools::parse_arguments(&json!({"value": 3})).unwrap(),
        json!({"value": 3})
    );
    for raw in [json!(null), json!("bad"), json!("")] {
        assert!(tools::parse_arguments(&raw).is_err());
    }
}
#[test]
fn cancelled_conversation_sends_no_request_or_events() {
    let (mut proxy, events) = crate::ai::tests::proxy();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let mut owner = crate::jobs::JobOwner::default();
    let ticket = owner.start(None);
    owner.cancel();
    runtime.block_on(run_conversation(
        ConversationContext {
            proxy: &mut proxy,
            params: &SineParams::default(),
            cfg: &AiConfig::default(),
            ticket,
            client: &reqwest::Client::new(),
            locked: vec![],
        },
        vec![],
    ));
    assert!(events.0.lock().unwrap().is_empty());
}

use crate::tests::support::mock_chat_server as server;
fn conversation(responses: Vec<(u16, String)>) -> (Vec<Value>, Vec<String>, usize) {
    let (url, worker) = server(responses);
    let cfg = AiConfig {
        provider: AiProvider::Ollama,
        ollama_url: url,
        ..AiConfig::default()
    };
    let params = std::sync::Arc::new(SineParams::default());
    let (mut proxy, events) = crate::ai::tests::executing_proxy(params.clone());
    let mut owner = crate::jobs::JobOwner::default();
    let ticket = owner.start(None);
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(run_conversation(
            ConversationContext {
                proxy: &mut proxy,
                params: &params,
                cfg: &cfg,
                ticket,
                client: &reqwest::Client::new(),
                locked: vec![],
            },
            vec![
                (Role::User, "make a bass".into()),
                (Role::Tool, "internal log".into()),
            ],
        ));
    let requests = worker.join().unwrap();
    let mut replies = vec![];
    let mut writes = 0;
    for event in events.0.lock().unwrap().iter_mut() {
        event.map(|event: &ChatEvent, _| {
            if let ChatEvent::Receive(_, text) = event {
                replies.push(text.clone());
            }
        });
        event.map(|event: &vizia_plug::widgets::RawParamEvent, _| {
            if matches!(
                event,
                vizia_plug::widgets::RawParamEvent::SetParameterNormalized(..)
            ) {
                writes += 1;
            }
        });
    }
    (requests, replies, writes)
}
fn reply(message: Value) -> String {
    json!({"choices":[{"message":message}]}).to_string()
}
fn tool_turn() -> String {
    reply(
        json!({"role":"assistant","content":null,"tool_calls":[{"id":"call-1","type":"function","function":{"name":"set_parameter","arguments":"{\"parameter\":\"filter_cutoff\",\"value\":20000}"}}]}),
    )
}
#[test]
fn conversation_executes_tool_then_returns_final_reply() {
    let (requests, replies, writes) = conversation(vec![
        (200, tool_turn()),
        (
            200,
            reply(json!({"role":"assistant","content":"Bass ready"})),
        ),
    ]);
    assert_eq!(replies, ["Bass ready"]);
    assert_eq!(writes, 1);
    assert_eq!(requests.len(), 2);
    let messages = requests[0]["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0]["role"], "system");
    assert_eq!(messages[1]["role"], "user");
    let tool = requests[1]["messages"].as_array().unwrap().last().unwrap();
    assert_eq!(tool["role"], "tool");
    assert_eq!(tool["tool_call_id"], "call-1");
    assert_eq!(
        serde_json::from_str::<Value>(tool["content"].as_str().unwrap()).unwrap()["status"],
        "applied"
    );
}
#[test]
fn conversation_reports_http_and_malformed_response_errors() {
    for (status, body, expected) in [
        (401, "unauthorized", "Unauthorized"),
        (402, "credits", "Payment required"),
        (429, "slow down", "Rate limited"),
        (500, "failed", "API error"),
        (200, "not json", "Could not parse response"),
    ] {
        let (_, replies, writes) = conversation(vec![(status, body.into())]);
        assert_eq!(writes, 0);
        assert_eq!(replies.len(), 1);
        assert!(replies[0].contains(expected));
    }
}
#[test]
fn conversation_caps_tool_rounds_and_handles_empty_reply() {
    let (_, replies, writes) = conversation(vec![(200, tool_turn()); MAX_ROUNDS]);
    assert_eq!(writes, MAX_ROUNDS);
    assert!(replies[0].contains("too many tool calls"));
    let (_, replies, writes) = conversation(vec![(200, reply(json!({"content":" "})))]);
    assert_eq!(writes, 0);
    assert_eq!(replies, ["Done."]);
}

#[test]
fn google_requests_use_google_key_endpoint_and_model() {
    let cfg = AiConfig {
        provider: AiProvider::GoogleAiStudio,
        api_key: "openrouter-only".into(),
        gemini_api_key: " google-only ".into(),
        gemini_model: " gemini-3.8-flash ".into(),
        ..AiConfig::default()
    };
    assert!(cfg.readiness_error().is_none());
    let body = json!({"model": cfg.request_model(), "messages": [], "tools": tools::tool_schema()});
    let request = cfg
        .build_chat_request(&reqwest::Client::new(), &body)
        .build()
        .unwrap();
    assert_eq!(request.url().as_str(), GEMINI_URL);
    assert_eq!(request.headers()["authorization"], "Bearer google-only");
    assert!(!request.headers().contains_key("HTTP-Referer"));
    let sent: Value = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
    assert_eq!(sent["model"], "gemini-3.8-flash");
    assert_eq!(sent["tools"], tools::tool_schema());
}

#[test]
fn google_settings_roundtrip_independently_and_require_google_credentials() {
    let dir = TempDir::new();
    let path = dir.0.join("config.json");
    let mut cfg = AiConfig {
        provider: AiProvider::GoogleAiStudio,
        api_key: "openrouter-key".into(),
        ..AiConfig::default()
    };
    assert!(cfg.readiness_error().unwrap().contains("Google AI Studio"));
    cfg.gemini_api_key = "google-key".into();
    cfg.gemini_model = "custom-gemini-model".into();
    cfg.save_to(&path).unwrap();
    let loaded = AiConfig::load_from(&path);
    assert_eq!(loaded.provider, AiProvider::GoogleAiStudio);
    assert_eq!(loaded.request_model(), "custom-gemini-model");
    assert_eq!(loaded.api_key, "openrouter-key");
    assert_eq!(loaded.gemini_api_key, "google-key");
    cfg.gemini_model = " ".into();
    assert!(cfg.readiness_error().is_some());
    for code in [400, 401, 403, 404, 429] {
        let message = cfg.api_error(code, "example error");
        assert!(message.contains("Google AI Studio"));
        assert!(!message.contains("OpenRouter"));
    }
}

#[test]
fn structurally_invalid_success_responses_never_dispatch_tools() {
    for payload in [
        json!({}),
        json!({"choices":[]}),
        json!({"choices":[{"message":{}}]}),
        json!({"choices":[{"message":{"content":42}}]}),
        json!({"choices":[{"message":{"content":"hi","tool_calls":{}}}]}),
        json!({"choices":[{"message":{"tool_calls":[{"function":{"name":"save_preset","arguments":{}}}]}}]}),
    ] {
        assert!(validate_response(&payload).is_err());
        let (_, replies, writes) = conversation(vec![(200, payload.to_string())]);
        assert_eq!(writes, 0);
        assert!(replies[0].contains("Invalid AI response"));
    }
}

#[test]
fn malformed_tool_arguments_are_failed_and_opaque_metadata_is_echoed() {
    let assistant = json!({
        "role":"assistant", "content":null,
        "provider_extension":{"opaque":"preserve this"},
        "tool_calls":[{"id":"bad-args","type":"function",
            "extra_content":{"google":{"thought_signature":"opaque signature"}},
            "function":{"name":"save_preset","arguments":"{"}}]
    });
    let (requests, replies, writes) = conversation(vec![
        (200, reply(assistant.clone())),
        (200, reply(json!({"content":"Invalid input handled"}))),
    ]);
    assert_eq!(writes, 0);
    assert_eq!(replies, ["Invalid input handled"]);
    let messages = requests[1]["messages"].as_array().unwrap();
    assert_eq!(messages[2], assistant);
    let result: Value = serde_json::from_str(messages[3]["content"].as_str().unwrap()).unwrap();
    assert_eq!(result["status"], "failed");
    assert!(result["error"].as_str().unwrap().contains("argument JSON"));
}

fn accept_with_deadline(listener: &std::net::TcpListener) -> std::net::TcpStream {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        match listener.accept() {
            Ok((stream, _)) => return stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(std::time::Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(error) => panic!("accept: {error}"),
        }
    }
}

fn read_http_request(stream: &mut std::net::TcpStream) {
    use std::io::Read;
    let mut bytes = vec![];
    let mut scratch = [0; 4096];
    loop {
        let count = stream.read(&mut scratch).unwrap();
        assert!(count > 0);
        bytes.extend_from_slice(&scratch[..count]);
        if request_is_complete(&bytes) {
            return;
        }
    }
}

fn request_is_complete(bytes: &[u8]) -> bool {
    let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") else {
        return false;
    };
    let headers = String::from_utf8_lossy(&bytes[..end]);
    let length: usize = headers
        .lines()
        .find_map(|line| {
            line.to_lowercase()
                .strip_prefix("content-length:")
                .map(|value| value.trim().parse().unwrap())
        })
        .unwrap();
    bytes.len() >= end + 4 + length
}

fn stalled_http_response(
    body_started: bool,
) -> (
    String,
    std::sync::mpsc::Receiver<()>,
    std::sync::mpsc::Sender<()>,
    std::thread::JoinHandle<()>,
) {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut stream = accept_with_deadline(&listener);
        stream.set_nonblocking(false).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        read_http_request(&mut stream);
        if body_started {
            stream.write_all(b"HTTP/1.1 200 Test\r\nContent-Length: 100\r\nContent-Type: application/json\r\n\r\n{").unwrap();
        }
        ready_tx.send(()).unwrap();
        release_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    });
    (url, ready_rx, release_tx, worker)
}

#[test]
fn cancellation_drops_stalled_header_and_body_waits_and_allows_restart() {
    for body_started in [false, true] {
        let (url, ready, release, server) = stalled_http_response(body_started);
        let cfg = AiConfig {
            provider: AiProvider::Ollama,
            ollama_url: url,
            ..AiConfig::default()
        };
        let mut owner = crate::jobs::JobOwner::default();
        let ticket = owner.start(None);
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let worker = runtime.spawn(async move {
            request_response(
                &reqwest::Client::new(),
                &cfg,
                &json!({"messages":[]}),
                &ticket,
            )
            .await
        });
        ready.recv_timeout(Duration::from_secs(2)).unwrap();
        owner.cancel();
        let replacement = owner.start(None);
        let result = runtime
            .block_on(async { tokio::time::timeout(Duration::from_secs(1), worker).await })
            .unwrap()
            .unwrap();
        assert_eq!(result.unwrap_err(), "Request cancelled");
        assert!(replacement.is_current());
        // The server remained stalled throughout cancellation.
        release.send(()).unwrap();
        server.join().unwrap();
    }
}

#[test]
fn stalled_body_wait_times_out_with_explicit_deadline() {
    let (url, ready, release, server) = stalled_http_response(true);
    let cfg = AiConfig {
        provider: AiProvider::Ollama,
        ollama_url: url,
        ..AiConfig::default()
    };
    let mut owner = crate::jobs::JobOwner::default();
    let ticket = owner.start(None);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let worker = runtime.spawn(async move {
        request_response_with_timeout(
            &reqwest::Client::new(),
            &cfg,
            &json!({"messages":[]}),
            &ticket,
            Duration::from_millis(100),
        )
        .await
    });
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    let result = runtime
        .block_on(async { tokio::time::timeout(Duration::from_secs(1), worker).await })
        .unwrap()
        .unwrap();
    assert!(result.unwrap_err().contains("timed out"));
    release.send(()).unwrap();
    server.join().unwrap();
}

#[test]
fn incomplete_tool_calls_identify_invalid_provider_responses() {
    for call in [
        json!({"id":"","function":{"name":"get_state","arguments":{}}}),
        json!({"id":"1","function":{"name":"","arguments":{}}}),
        json!({"id":"1","function":{"name":"get_state"}}),
    ] {
        let response = json!({"choices":[{"message":{"tool_calls":[call]}}]});
        assert!(
            validate_response(&response)
                .unwrap_err()
                .contains("incomplete tool call")
        );
    }
}

#[test]
fn cli_providers_use_their_own_paths_models_and_readiness() {
    let dir = TempDir::new();
    let binary = dir.0.join("fake-claude");
    std::fs::write(&binary, "#!/bin/sh\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut cfg = AiConfig {
        provider: AiProvider::ClaudeCode,
        claude_cli_path: binary.to_str().unwrap().into(),
        claude_model: " sonnet ".into(),
        ..AiConfig::default()
    };
    assert!(cfg.readiness_error().is_none());
    assert_eq!(cfg.request_model(), "sonnet");
    cfg.claude_cli_path = "/definitely/missing".into();
    assert!(cfg.readiness_error().unwrap().contains("Claude Code"));
    cfg.provider = AiProvider::Antigravity;
    cfg.antigravity_cli_path = "/definitely/missing".into();
    assert!(cfg.readiness_error().unwrap().contains("Antigravity"));
    cfg.provider = AiProvider::OpenCode;
    cfg.opencode_cli_path = "/definitely/missing".into();
    assert!(cfg.readiness_error().unwrap().contains("OpenCode"));
    assert_eq!(cfg.request_model(), DEFAULT_OPENCODE_MODEL);
}

#[test]
fn cli_provider_settings_serialize_with_snake_case_and_defaults() {
    let cfg: AiConfig = serde_json::from_str(r#"{"provider":"claude_code"}"#).unwrap();
    assert_eq!(cfg.provider, AiProvider::ClaudeCode);
    assert_eq!(cfg.opencode_model, DEFAULT_OPENCODE_MODEL);
    assert!(cfg.claude_cli_path.is_empty());
    let encoded = serde_json::to_value(AiConfig {
        provider: AiProvider::OpenCode,
        ..AiConfig::default()
    })
    .unwrap();
    assert_eq!(encoded["provider"], "open_code");
    let encoded = serde_json::to_value(AiConfig {
        provider: AiProvider::Antigravity,
        ..AiConfig::default()
    })
    .unwrap();
    assert_eq!(encoded["provider"], "antigravity");
}

#[test]
fn cli_provider_errors_name_the_cli_and_never_openrouter() {
    for provider in [
        AiProvider::ClaudeCode,
        AiProvider::OpenCode,
        AiProvider::Antigravity,
    ] {
        let cfg = AiConfig {
            provider,
            ..AiConfig::default()
        };
        for code in [401, 403, 404, 429] {
            let message = cfg.api_error(code, "detail");
            assert!(!message.contains("OpenRouter"), "{message}");
            assert!(message.ends_with("detail"), "{message}");
        }
        assert!(cfg.api_error(401, "").contains("CLI"));
    }
}

#[test]
fn bad_request_errors_include_provider_specific_guidance_and_details() {
    for (provider, prefix) in [
        (AiProvider::GoogleAiStudio, "Google AI Studio rejected"),
        (AiProvider::Ollama, "API error 400"),
    ] {
        let config = AiConfig {
            provider,
            ..Default::default()
        };
        let message = config.api_error(400, "invalid input");
        assert!(message.starts_with(prefix));
        assert!(message.ends_with("invalid input"));
    }
}
