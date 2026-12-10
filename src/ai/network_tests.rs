use super::*;
use crate::jobs::{EditorServices, JobOwner};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

const IO_LIMIT: Duration = Duration::from_secs(2);

enum Response {
    DeclaredOversize,
    ChunkedOversize,
    DelayedToolBody,
}

/// The barrier is sent after the request has been read and response headers
/// have been written. Release controls delayed body delivery; no race sleeps.
struct MockResponse {
    address: SocketAddr,
    ready: Receiver<()>,
    release: Sender<()>,
    worker: Option<JoinHandle<Result<(), String>>>,
}

impl MockResponse {
    fn new(response: Response) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (ready_tx, ready) = channel();
        let (release, release_rx) = channel();
        let worker = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().map_err(|error| error.to_string())?;
            stream
                .set_read_timeout(Some(IO_LIMIT))
                .map_err(|error| error.to_string())?;
            stream
                .set_write_timeout(Some(IO_LIMIT))
                .map_err(|error| error.to_string())?;
            if !read_request(&mut stream)? {
                // Cleanup connects to wake accept if a test fails before sending.
                return Ok(());
            }
            match response {
                Response::DeclaredOversize => {
                    write!(stream, "HTTP/1.1 200 Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", MAX_RESPONSE_BYTES + 1)
                        .map_err(|error| error.to_string())?;
                    ready_tx.send(()).map_err(|error| error.to_string())?;
                    release_rx
                        .recv_timeout(IO_LIMIT)
                        .map_err(|error| error.to_string())?;
                }
                Response::ChunkedOversize => {
                    stream.write_all(b"HTTP/1.1 200 Test\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n")
                        .map_err(|error| error.to_string())?;
                    ready_tx.send(()).map_err(|error| error.to_string())?;
                    let chunk = vec![b'x'; 64 * 1024];
                    // This exercises the incremental limit when Content-Length
                    // is absent, including arbitrary transport chunk splitting.
                    for _ in 0..=MAX_RESPONSE_BYTES / chunk.len() {
                        if !write_while_connected(&mut stream, b"10000\r\n")?
                            || !write_while_connected(&mut stream, &chunk)?
                            || !write_while_connected(&mut stream, b"\r\n")?
                        {
                            return Ok(());
                        }
                    }
                    write_while_connected(&mut stream, b"0\r\n\r\n")?;
                }
                Response::DelayedToolBody => {
                    let body = json!({"choices":[{"message":{
                        "content":"A late reply", "tool_calls":[{
                            "id":"late-write", "type":"function", "function":{
                                "name":"set_parameter", "arguments":{
                                    "parameter":"attack", "value":0.5
                                }
                            }
                        }]
                    }}]})
                    .to_string();
                    write!(stream, "HTTP/1.1 200 Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{{", body.len())
                        .map_err(|error| error.to_string())?;
                    ready_tx.send(()).map_err(|error| error.to_string())?;
                    release_rx
                        .recv_timeout(IO_LIMIT)
                        .map_err(|error| error.to_string())?;
                    write_while_connected(&mut stream, &body.as_bytes()[1..])?;
                }
            }
            Ok(())
        });
        Self {
            address,
            ready,
            release,
            worker: Some(worker),
        }
    }

    fn config(&self) -> AiConfig {
        AiConfig {
            provider: AiProvider::Ollama,
            ollama_url: format!("http://{}", self.address),
            ..AiConfig::default()
        }
    }

    fn finish(mut self) {
        let _ = self.release.send(());
        self.worker.take().unwrap().join().unwrap().unwrap();
    }
}

impl Drop for MockResponse {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = self.release.send(());
            // Wake blocking accept on failure, then let bounded socket IO exit.
            let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(50));
            let _ = worker.join();
        }
    }
}

fn read_request(stream: &mut TcpStream) -> Result<bool, String> {
    let mut bytes = Vec::new();
    let mut scratch = [0; 4096];
    loop {
        let count = stream
            .read(&mut scratch)
            .map_err(|error| error.to_string())?;
        if count == 0 {
            return Ok(false);
        }
        bytes.extend_from_slice(&scratch[..count]);
        if bytes.len() > 64 * 1024 {
            return Err("mock request unexpectedly large".into());
        }
        if let Some(end) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            let headers = String::from_utf8_lossy(&bytes[..end]);
            let length: usize = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse().unwrap())
                })
                .ok_or("request did not declare Content-Length")?;
            if bytes.len() >= end + 4 + length {
                return Ok(true);
            }
        }
    }
}

fn write_while_connected(stream: &mut TcpStream, bytes: &[u8]) -> Result<bool, String> {
    match stream.write_all(bytes) {
        Ok(()) => Ok(true),
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::BrokenPipe
                    | std::io::ErrorKind::ConnectionReset
                    | std::io::ErrorKind::ConnectionAborted
            ) =>
        {
            Ok(false)
        }
        Err(error) => Err(error.to_string()),
    }
}

#[test]
fn shared_client_rejects_declared_and_streamed_body_overflow() {
    let services = EditorServices::default();
    let runtime = services.runtime.as_ref().unwrap();
    for response in [Response::DeclaredOversize, Response::ChunkedOversize] {
        let server = MockResponse::new(response);
        let cfg = server.config();
        let mut owner = JobOwner::default();
        let ticket = owner.start(None);
        let client = services.client.clone();
        let worker = runtime.spawn(async move {
            request_response(&client, &cfg, &json!({"messages":[]}), &ticket).await
        });
        server.ready.recv_timeout(IO_LIMIT).unwrap();
        let result = runtime
            .block_on(async { tokio::time::timeout(IO_LIMIT, worker).await })
            .unwrap()
            .unwrap();
        assert_eq!(result.unwrap_err(), "AI response exceeded the 4 MiB limit");
        server.finish();
    }
}

#[test]
fn cancelling_shared_client_body_wait_suppresses_late_reply_and_parameter_command() {
    for target in [tools::CommandTarget::Chat, tools::CommandTarget::AudioCopy] {
        let services = EditorServices::default();
        let runtime = services.runtime.as_ref().unwrap();
        let server = MockResponse::new(Response::DelayedToolBody);
        let cfg = server.config();
        let mut owner = JobOwner::default();
        let ticket = owner.start(None);
        let client = services.client.clone();
        let (mut proxy, events) = crate::ai::tests::proxy();
        let worker = runtime.spawn(async move {
            match target {
                tools::CommandTarget::Chat => {
                    run_conversation(
                        ConversationContext {
                            proxy: &mut proxy,
                            params: &SineParams::default(),
                            cfg: &cfg,
                            ticket,
                            client: &client,
                            locked: vec![],
                        },
                        vec![],
                    )
                    .await
                }
                tools::CommandTarget::AudioCopy => {
                    use crate::audio_copy::{
                        cloud::{CloudMatch, match_cloud},
                        separate::{Stem, StemKind},
                    };
                    let stem = Stem {
                        label: "tone".into(),
                        samples: std::sync::Arc::new(vec![0.25; 64]),
                        sample_rate: 16000,
                        kind: StemKind::Full,
                    };
                    match_cloud(
                        &mut proxy,
                        ticket,
                        CloudMatch {
                            params: &SineParams::default(),
                            cfg: &cfg,
                            stem: &stem,
                            client: &client,
                        },
                    )
                    .await;
                }
            }
        });
        server.ready.recv_timeout(IO_LIMIT).unwrap();
        owner.cancel();
        let replacement = owner.start(None);
        runtime
            .block_on(async { tokio::time::timeout(IO_LIMIT, worker).await })
            .unwrap()
            .unwrap();
        assert!(replacement.is_current());
        assert!(events.0.lock().unwrap().is_empty());
        // Complete the valid response only after cancellation has returned.
        server.finish();
        assert!(events.0.lock().unwrap().is_empty());
    }
}

#[test]
fn cancelling_a_pending_tool_call_ends_chat_and_audio_match_without_a_reply() {
    use crate::audio_copy::{
        cloud::{CloudMatch, match_cloud},
        separate::{Stem, StemKind},
    };
    use vizia_plug::vizia::{
        context::EventProxy,
        prelude::{Entity, Event},
    };
    #[derive(Clone)]
    struct Commands(Sender<Event>);
    impl EventProxy for Commands {
        fn send(&self, event: Event) -> Result<(), ()> {
            self.0.send(event).map_err(|_| ())
        }
        fn make_clone(&self) -> Box<dyn EventProxy> {
            Box::new(self.clone())
        }
    }
    for target in [tools::CommandTarget::Chat, tools::CommandTarget::AudioCopy] {
        let payload = json!({"choices":[{"message":{"tool_calls":[{"id":"write","function":{"name":"set_parameter","arguments":{"parameter":"attack","value":0.2}}}]}}]});
        let (url, server) =
            crate::tests::support::mock_chat_server(vec![(200, payload.to_string())]);
        let cfg = AiConfig {
            provider: AiProvider::Ollama,
            ollama_url: url,
            ..Default::default()
        };
        let (tx, rx) = channel();
        let mut proxy = ContextProxy {
            current: Entity::root(),
            event_proxy: Some(Box::new(Commands(tx))),
        };
        let mut owner = JobOwner::default();
        let ticket = owner.start(None);
        let services = EditorServices::default();
        let runtime = services.runtime.unwrap();
        let worker = runtime.spawn(async move {
            let params = SineParams::default();
            match target {
                tools::CommandTarget::Chat => {
                    run_conversation(
                        ConversationContext {
                            proxy: &mut proxy,
                            params: &params,
                            cfg: &cfg,
                            ticket,
                            client: &services.client,
                            locked: vec![],
                        },
                        vec![],
                    )
                    .await
                }
                tools::CommandTarget::AudioCopy => {
                    let stem = Stem {
                        label: "tone".into(),
                        samples: std::sync::Arc::new(vec![0.; 64]),
                        sample_rate: 16000,
                        kind: StemKind::Full,
                    };
                    match_cloud(
                        &mut proxy,
                        ticket,
                        CloudMatch {
                            params: &params,
                            cfg: &cfg,
                            stem: &stem,
                            client: &services.client,
                        },
                    )
                    .await;
                }
            }
        });
        let mut event = rx.recv_timeout(IO_LIMIT).unwrap();
        let mut command = None;
        event.map(|e: &ChatEvent, _| {
            if let ChatEvent::Command(c) = e {
                command = Some(c.clone())
            }
        });
        event.map(|e: &crate::audio_copy::ui::AudioCopyEvent, _| {
            if let crate::audio_copy::ui::AudioCopyEvent::Command(c) = e {
                command = Some(c.clone())
            }
        });
        let command = command.expect("tool call should wait for the editor");
        owner.cancel();
        command.reject();
        runtime
            .block_on(async { tokio::time::timeout(IO_LIMIT, worker).await })
            .unwrap()
            .unwrap();
        assert!(rx.try_iter().next().is_none());
        assert_eq!(server.join().unwrap().len(), 1);
    }
}
