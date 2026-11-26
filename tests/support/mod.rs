#![allow(dead_code)]
use nice_plug::prelude::*;
use osc3_mcp_rust::SineSynth;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct TempDir(pub PathBuf);
impl TempDir {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "osc3-tests-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn with_buffer(channels: &mut [Vec<f32>], f: impl FnOnce(&mut Buffer)) {
    let len = channels[0].len();
    assert!(channels.iter().all(|c| c.len() == len));
    let mut buffer = Buffer::default();
    // All slices have equal length, remain alive, and are exclusively borrowed
    // until the callback returns and the Buffer is dropped.
    unsafe {
        buffer.set_slices(len, |slices| {
            slices.extend(channels.iter_mut().map(Vec::as_mut_slice))
        });
    }
    f(&mut buffer);
}

#[derive(Default)]
pub struct Host {
    pub events: VecDeque<NoteEvent<()>>,
}
impl ActivateContext<SineSynth> for Host {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute(&self, _: ()) {}
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}
impl ProcessContext<SineSynth> for Host {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn execute_background(&self, _: ()) {}
    fn execute_gui(&self, _: ()) {}
    fn transport(&self) -> &Transport {
        panic!("synth should not query transport")
    }
    fn next_event(&mut self) -> Option<NoteEvent<()>> {
        self.events.pop_front()
    }
    fn request_restart(&self) {
        panic!("unexpected host restart");
    }
    fn try_send_event(
        &mut self,
        _: NoteEvent<()>,
    ) -> Result<(), (NoteEvent<()>, nice_plug::context::process::SendEventError)> {
        panic!("synth should not emit MIDI")
    }
    fn set_latency_samples(&self, _: u32) {}
    fn set_current_voice_capacity(&self, _: u32) {}
}
pub fn synth(sr: f32) -> SineSynth {
    let mut synth = SineSynth::default();
    assert!(synth.activate(
        &SineSynth::AUDIO_IO_LAYOUTS[0],
        &BufferConfig {
            sample_rate: sr,
            min_buffer_size: Some(1),
            max_buffer_size: 4096,
            process_mode: ProcessMode::Realtime,
        },
        &mut Host::default()
    ));
    // The real host initializes parameter smoothers before processing. Mirror
    // that step here; Plugin::activate alone does not initialize them.
    reset_smoothers(synth.params().as_ref());
    synth
}
pub fn reset_smoothers(params: &dyn Params) {
    for (_, ptr, _) in params.param_map() {
        if let nice_plug::params::internals::ParamPtr::FloatParam(ptr) = ptr {
            // params owns every pointee and remains alive throughout this loop.
            let param = unsafe { &*ptr };
            param.smoothed.reset(param.value());
        }
    }
}
pub fn on(note: u8, timing: u32) -> NoteEvent<()> {
    NoteEvent::NoteOn {
        timing,
        voice_id: nice_plug::midi::VoiceID::Wildcard,
        channel: nice_plug::midi::Channel::Number(0),
        key: nice_plug::midi::Key::Number(note),
        velocity: 0.8,
    }
}
pub fn off(note: u8, timing: u32) -> NoteEvent<()> {
    NoteEvent::NoteOff {
        timing,
        voice_id: nice_plug::midi::VoiceID::Wildcard,
        channel: nice_plug::midi::Channel::Number(0),
        key: nice_plug::midi::Key::Number(note),
        velocity: 0.0,
    }
}
pub fn render(synth: &mut SineSynth, len: usize, events: Vec<NoteEvent<()>>) -> Vec<Vec<f32>> {
    let mut channels = vec![vec![0.0; len]; 2];
    let mut host = Host {
        events: events.into(),
    };
    with_buffer(&mut channels, |buffer| {
        assert_eq!(
            synth.process(
                buffer,
                &mut AuxiliaryBuffers {
                    inputs: &mut [],
                    outputs: &mut []
                },
                &mut host
            ),
            ProcessStatus::Normal
        );
    });
    assert!(host.events.is_empty());
    channels
}

use serde_json::Value;
// Local HTTP fixture exercises the real async conversation loop and dispatcher.
// No external service, credentials, or model is used.
pub fn mock_chat_server(
    responses: Vec<(u16, String)>,
) -> (String, std::thread::JoinHandle<Vec<Value>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        let mut requests = vec![];
        for (status, body) in responses {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            std::time::Instant::now() < deadline,
                            "mock server did not receive request"
                        );
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    Err(e) => panic!("accept: {e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut bytes = vec![];
            let mut scratch = [0; 4096];
            let (header_end, content_len) = loop {
                let n = stream.read(&mut scratch).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&scratch[..n]);
                if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    let header = String::from_utf8_lossy(&bytes[..end]);
                    assert!(header.starts_with("POST /v1/chat/completions "));
                    let len: usize = header
                        .lines()
                        .find_map(|line| {
                            line.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse().unwrap())
                        })
                        .unwrap();
                    break (end + 4, len);
                }
            };
            while bytes.len() < header_end + content_len {
                let n = stream.read(&mut scratch).unwrap();
                assert!(n > 0);
                bytes.extend_from_slice(&scratch[..n]);
            }
            requests.push(
                serde_json::from_slice(&bytes[header_end..header_end + content_len]).unwrap(),
            );
            write!(stream, "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
        requests
    });
    (url, worker)
}
