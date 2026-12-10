use super::tests::{clip, stem};
use super::*;
use crate::{
    ai::llm::{AiConfig, AiProvider},
    jobs::WorkerBudget,
    tests::{
        support::{TempDir, mock_chat_server},
        ui_workers::WorkerEvents,
    },
};

static AVAILABLE: WorkerBudget = WorkerBudget::new(64);
static UNAVAILABLE: WorkerBudget = WorkerBudget::new(0);
fn model(services: EditorServices) -> AudioCopyState {
    AudioCopyState::new(
        Arc::new(SineParams::default()),
        PreviewPlayer::channel().0,
        Arc::new(EditorServices {
            cpu_workers: &AVAILABLE,
            file_pickers: &AVAILABLE,
            network_workers: &AVAILABLE,
            ..services
        }),
    )
}
#[test]
fn upload_reports_dismissal_missing_file_and_busy_workers() {
    let mut events = WorkerEvents::new();
    let mut state = model(EditorServices {
        pick_audio: Arc::new(|| None),
        ..Default::default()
    });
    events.send(&mut state, AudioCopyEvent::PickFile);
    events.until(&mut state, |s| !s.jobs.is_active());
    assert_eq!(state.status, "Upload cancelled.");
    let dir = TempDir::new();
    let missing = dir.0.join("missing.wav");
    Arc::get_mut(&mut state.services).unwrap().pick_audio = Arc::new(move || Some(missing.clone()));
    events.send(&mut state, AudioCopyEvent::PickFile);
    events.until(&mut state, |s| !s.jobs.is_active());
    assert!(state.status.contains("Couldn't load"));
    Arc::get_mut(&mut state.services).unwrap().cpu_workers = &UNAVAILABLE;
    events.send(&mut state, AudioCopyEvent::PickFile);
    events.until(&mut state, |s| !s.jobs.is_active());
    assert!(state.status.contains("Audio workers are busy"));
    Arc::get_mut(&mut state.services).unwrap().file_pickers = &UNAVAILABLE;
    events.send(&mut state, AudioCopyEvent::PickFile);
    assert!(state.status.contains("dialogs are already open"));
}
#[test]
fn separation_reports_stems_fallback_and_invalid_audio() {
    let mut events = WorkerEvents::new();
    let mut state = model(Default::default());
    state.clip = Some(clip("tone"));
    for ml in [false, true] {
        events.send(&mut state, AudioCopyEvent::SetEngineMl(ml));
        events.send(&mut state, AudioCopyEvent::Separate);
        events.send(&mut state, AudioCopyEvent::Separate);
        events.until(&mut state, |s| !s.jobs.is_active());
        assert!(state.status.starts_with("Found"));
        assert!(!state.stems.is_empty());
    }
    state.clip.as_mut().unwrap().sample_rate = 0;
    events.send(&mut state, AudioCopyEvent::Separate);
    events.until(&mut state, |s| !s.jobs.is_active());
    assert!(state.status.starts_with("Separation failed"));
    Arc::get_mut(&mut state.services).unwrap().cpu_workers = &UNAVAILABLE;
    events.send(&mut state, AudioCopyEvent::Separate);
    assert!(state.status.contains("workers are busy"));
}
#[test]
fn matching_validates_source_runtime_credentials_and_capacity() {
    let mut events = WorkerEvents::new();
    let mut state = model(EditorServices {
        load_config: Arc::new(AiConfig::default),
        ..Default::default()
    });
    state.stems = Arc::from([stem()]);
    let source = state.generation;
    let stale = ClipGeneration::fresh();
    for ev in [
        AudioCopyEvent::MatchAi(stale, 0),
        AudioCopyEvent::MatchLocal(stale, 0),
    ] {
        events.send(&mut state, ev);
        assert!(!state.jobs.is_active());
    }
    state.begin();
    for ev in [
        AudioCopyEvent::MatchAi(source, 0),
        AudioCopyEvent::MatchLocal(source, 0),
    ] {
        events.send(&mut state, ev);
        assert_eq!(
            state.status,
            "Upload an audio clip or record system audio to begin."
        );
    }
    state.jobs.cancel();
    events.send(&mut state, AudioCopyEvent::MatchAi(source, 0));
    assert!(state.status.contains("API key"));
    let services = Arc::get_mut(&mut state.services).unwrap();
    services.cpu_workers = &UNAVAILABLE;
    services.network_workers = &UNAVAILABLE;
    services.load_config = Arc::new(|| AiConfig {
        provider: AiProvider::Ollama,
        ..Default::default()
    });
    for ev in [
        AudioCopyEvent::MatchAi(source, 0),
        AudioCopyEvent::MatchLocal(source, 0),
    ] {
        events.send(&mut state, ev);
        assert!(state.status.contains("workers are busy"));
    }
    Arc::get_mut(&mut state.services).unwrap().runtime = None;
    for ev in [
        AudioCopyEvent::MatchAi(source, 0),
        AudioCopyEvent::MatchLocal(source, 0),
    ] {
        events.send(&mut state, ev);
        assert!(state.status.contains("runtime unavailable"));
    }
}
#[test]
fn cloud_matching_completes_with_a_named_reply_when_provider_returns_empty_text() {
    let (url, server) = mock_chat_server(vec![(
        200,
        r#"{"choices":[{"message":{"content":""}}]}"#.into(),
    )]);
    let mut state = model(EditorServices {
        load_config: Arc::new(move || AiConfig {
            provider: AiProvider::Ollama,
            ollama_url: url.clone(),
            ..Default::default()
        }),
        ..Default::default()
    });
    state.stems = Arc::from([stem()]);
    let source = state.generation;
    let mut events = WorkerEvents::new();
    events.send(&mut state, AudioCopyEvent::MatchAi(source, 0));
    events.until(&mut state, |s| !s.jobs.is_active());
    assert_eq!(state.status, "Matched \"Bass\".");
    assert_eq!(server.join().unwrap().len(), 1);
}

#[test]
fn local_match_reports_unconfirmed_host_writes() {
    let mut state = model(Default::default());
    state.stems = Arc::from([stem()]);
    let generation = state.generation;
    let mut events = WorkerEvents::new();
    events.send(&mut state, AudioCopyEvent::MatchLocal(generation, 0));
    events.until(&mut state, |s| !s.jobs.is_active());
    assert!(
        state.status.contains("host has not confirmed"),
        "{}",
        state.status
    );
}

#[test]
fn preview_reports_saturation_and_ignores_missing_stems() {
    let (preview, _playback) = PreviewPlayer::channel();
    let mut state = model(Default::default());
    state.preview = preview;
    state.stems = Arc::from([stem()]);
    let source = state.generation;
    let mut events = WorkerEvents::new();
    events.send(&mut state, AudioCopyEvent::Play(source, 1));
    assert_eq!(
        state.status,
        "Upload an audio clip or record system audio to begin."
    );
    events.send(&mut state, AudioCopyEvent::Play(source, 0));
    assert!(state.status.contains("Bass"));
    events.send(&mut state, AudioCopyEvent::StopPlayback);
    assert!(!state.status.contains("busy"));
    for _ in 0..64 {
        events.send(&mut state, AudioCopyEvent::Play(source, 0));
    }
    assert!(state.status.contains("busy"));
    events.send(&mut state, AudioCopyEvent::StopPlayback);
    assert!(state.status.contains("Try Stop"));
}

#[test]
fn audio_copy_panel_offers_cancellation_only_while_busy() {
    for busy in [false, true] {
        let mut cx = Context::new();
        let mut state = model(Default::default());
        if busy {
            state.begin();
        }
        state.build(&mut cx);
        audio_copy_panel(&mut cx);
        assert_eq!(
            EventContext::new(&mut cx)
                .get_entities_by_class("ac-btn")
                .len(),
            1 + usize::from(busy)
        );
    }
}

#[test]
fn replaced_clip_rejects_its_commands_and_late_decode_results() {
    let mut state = model(Default::default());
    let old = state.begin();
    let current = state.begin();
    let mut events = WorkerEvents::new();
    let (request, reply) = tools::CommandRequest::new(&old, vec![]);
    events.send(&mut state, AudioCopyEvent::Command(request));
    assert_eq!(
        reply.blocking_recv().unwrap(),
        tools::CommandOutcome::Cancelled
    );
    events.send(
        &mut state,
        AudioCopyEvent::ClipLoaded(old, clip("obsolete")),
    );
    assert!(state.clip.is_none());
    assert!(state.jobs.accepts(&current));
}

#[test]
fn upload_decodes_the_selected_wav_and_displays_its_metadata() {
    let dir = TempDir::new();
    let path = dir.0.join("sine.wav");
    std::fs::write(
        &path,
        crate::audio_copy::tests::wav(&[16384; 1600], 1, 16000),
    )
    .unwrap();
    let mut state = model(EditorServices {
        pick_audio: Arc::new(move || Some(path.clone())),
        ..Default::default()
    });
    let mut events = WorkerEvents::new();
    events.send(&mut state, AudioCopyEvent::PickFile);
    events.until(&mut state, |s| !s.jobs.is_active());
    assert_eq!(state.clip_info, "sine.wav · 0.1s · 16000 Hz");
    assert_eq!(state.clip.as_ref().unwrap().samples[0], 0.5);
}

#[test]
fn cancelling_an_open_picker_preserves_the_current_clip() {
    let (entered, open) = std::sync::mpsc::channel();
    let (release, dismiss) = std::sync::mpsc::sync_channel(0);
    let dismiss = std::sync::Mutex::new(dismiss);
    let mut state = model(EditorServices {
        pick_audio: Arc::new(move || {
            entered.send(()).unwrap();
            dismiss.lock().unwrap().recv().unwrap();
            Some("cancelled.wav".into())
        }),
        ..Default::default()
    });
    state.clip = Some(clip("prior.wav"));
    let mut events = WorkerEvents::new();
    events.send(&mut state, AudioCopyEvent::PickFile);
    open.recv_timeout(Duration::from_secs(5)).unwrap();
    events.send(&mut state, AudioCopyEvent::CancelTask);
    release.send(()).unwrap();
    assert_eq!(state.clip.as_ref().unwrap().name, "prior.wav");
    assert_eq!(state.status, "Stopped.");
}

#[test]
fn cloud_matching_clears_busy_state_and_shows_provider_error() {
    let (url, server) = mock_chat_server(vec![(429, "quota reached".into())]);
    let mut state = model(EditorServices {
        load_config: Arc::new(move || AiConfig {
            provider: AiProvider::Ollama,
            ollama_url: url.clone(),
            ..Default::default()
        }),
        ..Default::default()
    });
    state.stems = Arc::from([stem()]);
    let source = state.generation;
    let mut events = WorkerEvents::new();
    events.send(&mut state, AudioCopyEvent::MatchAi(source, 0));
    events.until(&mut state, |s| !s.jobs.is_active());
    assert!(state.status.contains("Rate limited"));
    assert!(state.status.contains("quota reached"));
    assert_eq!(server.join().unwrap().len(), 1);
}
