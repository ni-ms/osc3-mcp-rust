use super::*;
use std::sync::Arc;
#[test]
fn wav_encoder_writes_pcm_header_and_clips_samples() {
    let wav = encode_wav_mono(&[-2.0, 0.0, 2.0], 16000, 16000);
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    assert_eq!(
        u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize,
        wav.len() - 8
    );
    assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1);
    assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 16000);
    assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
    let pcm: Vec<_> = wav[44..]
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    assert_eq!(pcm, [-32767, 0, 32767]);
}
#[test]
fn wav_resampling_interpolates_and_preserves_duration() {
    let wav = encode_wav_mono(&[0.0, 1.0], 2, 4);
    let pcm: Vec<_> = wav[44..]
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    assert_eq!(pcm, [0, 16383, 32767, 32767]);
    assert_eq!(
        encode_wav_mono(&[0.0; 480], 48000, 16000).len(),
        44 + 160 * 2
    );
    assert_eq!(encode_wav_mono(&[], 0, 0).len(), 44);
}
#[test]
fn cloud_tool_arguments_accept_objects_and_encoded_objects_and_reject_invalid_json() {
    assert_eq!(
        tools::parse_arguments(&json!("{\"value\":3}")).unwrap(),
        json!({"value":3})
    );
    assert_eq!(
        tools::parse_arguments(&json!({"value":3})).unwrap(),
        json!({"value":3})
    );
    for raw in [json!(null), json!("bad"), json!("")] {
        assert!(tools::parse_arguments(&raw).is_err());
    }
}
#[test]
fn missing_key_emits_match_done_without_sending_audio() {
    let (mut proxy, events) = crate::ai::tests::proxy();
    let stem = Stem {
        label: "test".into(),
        samples: Arc::new(vec![0.0]),
        sample_rate: 16000,
        kind: crate::audio_copy::separate::StemKind::Full,
    };
    let mut owner = crate::jobs::JobOwner::default();
    let ticket = owner.start(None);
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(match_cloud(
            &mut proxy,
            ticket,
            CloudMatch {
                params: &SineParams::default(),
                cfg: &AiConfig::default(),
                stem: &stem,
                client: &reqwest::Client::new(),
            },
        ));
    let mut events = events.0.lock().unwrap();
    assert_eq!(events.len(), 1);
    let mut done = false;
    events[0].map(|event: &AudioCopyEvent, _| {
        if let AudioCopyEvent::JobDone(_, text) = event {
            done = text.contains("API key");
        }
    });
    assert!(done);
}
#[test]
fn cloud_match_uploads_wav_executes_tool_and_finishes() {
    let tool = json!({"choices":[{"message":{"role":"assistant","tool_calls":[{"id":"match-1","function":{"name":"set_parameter","arguments":{"parameter":"attack","value":0.01}}}]}}]}).to_string();
    let final_reply = json!({"choices":[{"message":{"content":"Matched pad"}}]}).to_string();
    let (url, worker) =
        crate::tests::support::mock_chat_server(vec![(200, tool), (200, final_reply)]);
    let cfg = AiConfig {
        provider: crate::ai::llm::AiProvider::Ollama,
        ollama_url: url,
        ..AiConfig::default()
    };
    let stem = Stem {
        label: "pad".into(),
        samples: Arc::new(vec![0.25; 64]),
        sample_rate: 16000,
        kind: crate::audio_copy::separate::StemKind::Harmonic,
    };
    let params = Arc::new(SineParams::default());
    let (mut proxy, events) = crate::ai::tests::executing_proxy(params.clone());
    let mut owner = crate::jobs::JobOwner::default();
    let ticket = owner.start(None);
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(match_cloud(
            &mut proxy,
            ticket,
            CloudMatch {
                params: &params,
                cfg: &cfg,
                stem: &stem,
                client: &reqwest::Client::new(),
            },
        ));
    let requests = worker.join().unwrap();
    let audio = &requests[0]["messages"][1]["content"][1]["input_audio"];
    assert_eq!(audio["format"], "wav");
    let wav = base64::engine::general_purpose::STANDARD
        .decode(audio["data"].as_str().unwrap())
        .unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(wav.len(), 44 + 128);
    assert_eq!(
        requests[1]["messages"].as_array().unwrap().last().unwrap()["tool_call_id"],
        "match-1"
    );
    let mut done = vec![];
    let mut writes = 0;
    for event in events.0.lock().unwrap().iter_mut() {
        event.map(|event: &AudioCopyEvent, _| {
            if let AudioCopyEvent::JobDone(_, text) = event {
                done.push(text.clone());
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
    assert_eq!(done, ["Matched pad"]);
    assert_eq!(writes, 1);
}

#[test]
fn cloud_matching_preserves_six_round_cap_and_feature_completion() {
    let turn = json!({"choices":[{"message":{"role":"assistant","tool_calls":[
        {"id":"repeat","function":{"name":"set_parameter","arguments":{"parameter":"attack","value":0.01}}}
    ]}}]}).to_string();
    let (url, server) = crate::tests::support::mock_chat_server(vec![(200, turn); MAX_ROUNDS]);
    let cfg = AiConfig {
        provider: crate::ai::llm::AiProvider::Ollama,
        ollama_url: url,
        ..AiConfig::default()
    };
    let params = Arc::new(SineParams::default());
    let stem = Stem {
        label: "cap".into(),
        samples: Arc::new(vec![0.0; 16]),
        sample_rate: 16_000,
        kind: crate::audio_copy::separate::StemKind::Full,
    };
    let mut owner = crate::jobs::JobOwner::default();
    let ticket = owner.start(None);
    let (mut proxy, events) = crate::ai::tests::executing_proxy(params.clone());
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(match_cloud(
            &mut proxy,
            ticket,
            CloudMatch {
                params: &params,
                cfg: &cfg,
                stem: &stem,
                client: &reqwest::Client::new(),
            },
        ));
    assert_eq!(server.join().unwrap().len(), 6);
    let mut completion = Vec::new();
    for event in events.0.lock().unwrap().iter_mut() {
        event.map(|event: &AudioCopyEvent, _| {
            if let AudioCopyEvent::JobDone(_, text) = event {
                completion.push(text.clone());
            }
        });
    }
    assert_eq!(completion, ["Stopped after too many tool calls."]);
}

#[test]
fn invalid_audio_and_cancelled_jobs_emit_no_upload_or_parameter_command() {
    for (sample_rate, samples) in [(0, vec![0.0]), (16_000, vec![f32::NAN]), (1, vec![0.0; 31])] {
        let (mut proxy, events) = crate::ai::tests::proxy();
        let mut owner = crate::jobs::JobOwner::default();
        let ticket = owner.start(None);
        let stem = Stem {
            label: "invalid".into(),
            samples: Arc::new(samples),
            sample_rate,
            kind: crate::audio_copy::separate::StemKind::Full,
        };
        let cfg = AiConfig {
            provider: crate::ai::llm::AiProvider::Ollama,
            ..AiConfig::default()
        };
        tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(match_cloud(
                &mut proxy,
                ticket,
                CloudMatch {
                    params: &SineParams::default(),
                    cfg: &cfg,
                    stem: &stem,
                    client: &reqwest::Client::new(),
                },
            ));
        let mut captured = events.0.lock().unwrap();
        assert_eq!(captured.len(), 1);
        let mut rejected = false;
        captured[0].map(|event: &AudioCopyEvent, _| {
            rejected =
                matches!(event,AudioCopyEvent::JobDone(_,text) if text.contains("Audio input"));
        });
        assert!(rejected);
    }
    let (mut proxy, events) = crate::ai::tests::proxy();
    let mut owner = crate::jobs::JobOwner::default();
    let ticket = owner.start(None);
    owner.cancel();
    let stem = Stem {
        label: "cancelled".into(),
        samples: Arc::new(vec![0.0]),
        sample_rate: 16_000,
        kind: crate::audio_copy::separate::StemKind::Full,
    };
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(match_cloud(
            &mut proxy,
            ticket,
            CloudMatch {
                params: &SineParams::default(),
                cfg: &AiConfig::default(),
                stem: &stem,
                client: &reqwest::Client::new(),
            },
        ));
    assert!(events.0.lock().unwrap().is_empty());
}
