//! The "AUDIO COPY" tab: upload a clip, separate it into auditionable stems, and
//! replicate a chosen stem on the synth (locally or via the cloud AI).
//!
//! A stable editor-owned model with identified jobs and shared services. Heavy
//! decoding, separation and analysis run in admitted workers; validated commands
//! return to this model before the host gesture route is used.

use crate::ai::{
    preset::PresetData,
    tools::{self, CommandTarget},
};
use crate::jobs::{ClipGeneration, EditorServices, JobOwner, JobTicket};
use std::sync::Arc;
use std::time::{Duration, Instant};

use vizia_plug::vizia::prelude::*;

use crate::SineParams;

use super::decode::Clip;
use super::playback::PreviewPlayer;
use super::separate::{Engine, Stem};
use super::{analyze, cloud, separate};

pub const AUDIO_COPY_STYLES: &str = r#"
    .ac-root {
        padding: 12px;
        gap: 10px;
        background-color: #0A0A0C;
    }
    .ac-header { height: 26px; gap: 8px; alignment: center; }
    .ac-title {
        color: #F8FAFC;
        font-size: 12px;
        font-weight: 700;
        width: 1s;
    }
    .ac-btn {
        height: 26px;
        background-color: #1C1C22;
        border: 1px solid #2D2D34;
        corner-radius: 4px;
        color: #CBD5E1;
        font-size: 11px;
        padding-left: 12px;
        padding-right: 12px;
        alignment: center;
    }
    .ac-btn:hover { border-color: #6366F1; }
    .ac-btn-primary {
        height: 26px;
        background-color: #6366F1;
        corner-radius: 4px;
        color: #F8FAFC;
        font-size: 11px;
        padding-left: 12px;
        padding-right: 12px;
        alignment: center;
    }
    .ac-btn-primary:hover { background-color: #818CF8; }
    .ac-engine {
        height: 26px;
        background-color: #1C1C22;
        border: 1px solid #2D2D34;
        corner-radius: 4px;
        color: #94A3B8;
        font-size: 10px;
        padding-left: 10px;
        padding-right: 10px;
        alignment: center;
    }
    .ac-engine.selected { background-color: #6366F1; color: #F8FAFC; }
    .ac-row { gap: 6px; height: 26px; alignment: center; }
    .ac-caption { color: #64748B; font-size: 10px; font-weight: 700; }
    .ac-info { color: #94A3B8; font-size: 10px; height: 14px; }
    .ac-status { color: #A5B4FC; font-size: 10px; height: 14px; }
    .ac-list {
        height: 1s;
        background-color: #121216;
        border: 1px solid #2D2D34;
        corner-radius: 6px;
        padding: 6px;
    }
    .ac-stemrow {
        gap: 6px;
        height: 30px;
        alignment: center;
        padding-left: 4px;
        padding-right: 4px;
    }
    .ac-stemlabel { color: #E5E7EB; font-size: 11px; width: 1s; }
    .ac-smallbtn {
        height: 22px;
        background-color: #1C1C22;
        border: 1px solid #2D2D34;
        corner-radius: 4px;
        color: #CBD5E1;
        font-size: 10px;
        padding-left: 8px;
        padding-right: 8px;
        alignment: center;
    }
    .ac-smallbtn:hover { border-color: #6366F1; }
    .ac-smallbtn-primary {
        height: 22px;
        background-color: #6366F1;
        corner-radius: 4px;
        color: #F8FAFC;
        font-size: 10px;
        padding-left: 8px;
        padding-right: 8px;
        alignment: center;
    }
    .ac-smallbtn-primary:hover { background-color: #818CF8; }
"#;

/// A list-friendly view of a stem (the heavy samples live in `stems_full`).
#[derive(Clone, Data)]
pub struct StemView {
    pub label: String,
    pub index: usize,
}

pub enum AudioCopyEvent {
    PickFile,
    ClipLoaded(JobTicket, Clip),
    LoadFailed(JobTicket, String),
    SetEngineMl(bool),
    Separate,
    StemsReady(JobTicket, Vec<Stem>, Option<String>),
    SeparateFailed(JobTicket, String),
    Play(ClipGeneration, usize),
    StopPlayback,
    MatchLocal(ClipGeneration, usize),
    MatchAi(ClipGeneration, usize),
    MatchDone(JobTicket, String),
    Command(Arc<tools::CommandRequest>),
    CancelTask,
    Status(JobTicket, String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Idle,
    Loading,
    Separating,
    LocalMatching,
    AiMatching,
}

#[derive(Lens)]
pub struct AudioCopyState {
    params: Arc<SineParams>,
    preview: Arc<PreviewPlayer>,
    services: Arc<EditorServices>,
    jobs: JobOwner,
    generation: ClipGeneration,
    operation: Operation,
    status: String,
    clip_info: String,
    use_ml: bool,
    busy: bool,
    stems: Vec<StemView>,
    clip: Option<Clip>,
    stems_full: Vec<Stem>,
}

impl AudioCopyState {
    pub fn new(
        params: Arc<SineParams>,
        preview: Arc<PreviewPlayer>,
        services: Arc<EditorServices>,
    ) -> Self {
        Self {
            params,
            preview,
            services,
            jobs: JobOwner::default(),
            generation: ClipGeneration::fresh(),
            operation: Operation::Idle,
            status: "Upload an audio clip to begin.".into(),
            clip_info: String::new(),
            use_ml: false,
            busy: false,
            stems: Vec::new(),
            clip: None,
            stems_full: Vec::new(),
        }
    }
    fn begin(&mut self, operation: Operation) -> JobTicket {
        self.operation = operation;
        self.busy = true;
        self.jobs.start(Some(self.generation))
    }
    fn finish(&mut self, ticket: &JobTicket) -> bool {
        if !self.jobs.finish(ticket) {
            return false;
        }
        self.busy = false;
        self.operation = Operation::Idle;
        true
    }
}

impl Drop for AudioCopyState {
    fn drop(&mut self) {
        self.jobs.cancel();
        self.preview.stop_and_clear();
    }
}

impl Model for AudioCopyState {
    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|ev: &AudioCopyEvent, _meta| match ev {
            AudioCopyEvent::PickFile => {
                self.jobs.cancel();
                self.busy = false;
                self.operation = Operation::Idle;
                self.preview.stop_and_clear();
                self.generation = ClipGeneration::fresh();
                self.stems.clear();
                self.stems_full.clear();
                let Some(permit) = self.services.file_pickers.try_acquire() else {
                    self.status = "Audio file dialogs are already open. Dismiss one before uploading again.".into();
                    return;
                };
                let pick_file = self.services.pick_audio.clone();
                let cpu_workers = self.services.cpu_workers;
                let ticket = self.begin(Operation::Loading);
                self.status = "Choose an audio file…".into();
                cx.spawn(move |proxy| {
                    let picker_permit = permit;
                    let picked = pick_file();
                    drop(picker_permit);
                    if !ticket.is_current() { return; }
                    let Some(path) = picked else {
                        let _ = proxy.emit(AudioCopyEvent::LoadFailed(ticket, "Upload cancelled.".into()));
                        return;
                    };
                    let Some(cpu_permit) = cpu_workers.try_acquire() else {
                        let _ = proxy.emit(AudioCopyEvent::LoadFailed(ticket, "Audio workers are busy. Try uploading after processing finishes.".into()));
                        return;
                    };
                    let _cpu_permit = cpu_permit;
                    let deadline = Instant::now() + Duration::from_secs(60);
                    let stopped = || ticket.stopped_by(deadline);
                    match super::decode::load_clip_cancellable(&path, &stopped) {
                        Ok(clip) => { let _ = proxy.emit(AudioCopyEvent::ClipLoaded(ticket, clip)); }
                        Err(e) => { let _ = proxy.emit(AudioCopyEvent::LoadFailed(ticket, format!("Couldn't load: {e}"))); }
                    }
                });
            }
            AudioCopyEvent::ClipLoaded(ticket, clip) => {
                if !self.finish(ticket) { return; }
                self.clip_info = format!("{} · {:.1}s · {} Hz", clip.name, clip.duration_secs, clip.sample_rate);
                self.clip = Some(clip.clone());
                self.stems.clear(); self.stems_full.clear();
                self.status = "Loaded. Click Separate to isolate the elements.".into();
            }
            AudioCopyEvent::SetEngineMl(b) => self.use_ml = *b,
            AudioCopyEvent::Separate => {
                if self.busy { return; }
                let Some(clip) = self.clip.clone() else { self.status = "Upload a clip first.".into(); return; };
                let Some(permit) = self.services.cpu_workers.try_acquire() else {
                    self.status = "Audio workers are busy. Try again after processing finishes.".into(); return;
                };
                let engine = if self.use_ml { Engine::Ml } else { Engine::Dsp };
                let ticket = self.begin(Operation::Separating);
                self.status = "Separating…".into();
                cx.spawn(move |proxy| {
                    let _permit = permit;
                    let deadline = Instant::now() + Duration::from_secs(120);
                    let stopped = || ticket.stopped_by(deadline);
                    match separate::separate_cancellable(engine, &clip, &stopped) {
                        Ok((stems, note)) => { let _ = proxy.emit(AudioCopyEvent::StemsReady(ticket, stems, note)); }
                        Err(e) => { let _ = proxy.emit(AudioCopyEvent::SeparateFailed(ticket, e)); }
                    }
                });
            }
            AudioCopyEvent::StemsReady(ticket, stems, note) => {
                if !self.finish(ticket) { return; }
                self.stems = stems.iter().enumerate().map(|(index, s)| StemView { label: s.label.clone(), index }).collect();
                self.stems_full = stems.clone();
                self.status = match note {
                    Some(n) => format!("Found {} stems. {n}", stems.len()),
                    None => format!("Found {} stems. Play one, then Match it.", stems.len()),
                };
            }
            AudioCopyEvent::SeparateFailed(ticket, error) => {
                if self.finish(ticket) { self.status = format!("Separation failed: {error}"); }
            }
            AudioCopyEvent::Play(source, i) => {
                if *source != self.generation { return; }
                if let Some(stem) = self.stems_full.get(*i) {
                    self.status = match self.preview.audition(stem.samples.clone(), stem.sample_rate) {
                        Ok(_) => format!("▶ {}", stem.label),
                        Err(_) => "Preview commands are busy. Try Play again.".into(),
                    };
                }
            }
            AudioCopyEvent::StopPlayback => {
                if self.preview.stop().is_err() { self.status = "Preview commands are busy. Try Stop again.".into(); }
            }
            AudioCopyEvent::MatchLocal(source, i) => {
                if self.busy || *source != self.generation { return; }
                let Some(stem) = self.stems_full.get(*i).cloned() else { return; };
                let Some(rt) = self.services.runtime.clone() else { self.status = "Async runtime unavailable.".into(); return; };
                let Some(permit) = self.services.cpu_workers.try_acquire() else { self.status = "Audio workers are busy. Try again after processing finishes.".into(); return; };
                let base = PresetData::capture(&self.params);
                let params = self.params.clone();
                let ticket = self.begin(Operation::LocalMatching);
                self.status = format!("Matching \"{}\" locally…", stem.label);
                cx.spawn(move |proxy| {
                    let _permit = permit;
                    let deadline = Instant::now() + Duration::from_secs(60);
                    let stopped = || ticket.stopped_by(deadline);
                    let msg = match analyze::match_local_snapshot(&stem, base, &stopped) {
                        Ok(preset) => {
                            let result = rt.block_on(tools::apply_preset(proxy, &params, &preset, &ticket, CommandTarget::AudioCopy));
                            match result["status"].as_str() {
                                Some("applied") => format!("Matched \"{}\" locally — see the other tabs.", stem.label),
                                Some("timed_out") => "Match queued, but the host has not confirmed it. Check the controls before retrying.".into(),
                                Some("cancelled") => "Stopped.".into(),
                                _ => format!("Local match failed: {}", result["error"].as_str().unwrap_or("command could not be applied")),
                            }
                        }
                        Err(e) => e,
                    };
                    let _ = proxy.emit(AudioCopyEvent::MatchDone(ticket, msg));
                });
            }
            AudioCopyEvent::MatchAi(source, i) => {
                if self.busy || *source != self.generation { return; }
                let Some(stem) = self.stems_full.get(*i).cloned() else { return; };
                let Some(rt) = self.services.runtime.clone() else { self.status = "Async runtime unavailable.".into(); return; };
                let cfg = (self.services.load_config)();
                if let Some(error) = cfg.readiness_error() { self.status = error; return; }
                let Some(permit) = self.services.network_workers.try_acquire() else { self.status = "AI workers are busy. Try again after a request finishes.".into(); return; };
                let ticket = self.begin(Operation::AiMatching);
                self.status = format!("Asking the AI to match \"{}\"…", stem.label);
                let params = self.params.clone();
                let services = self.services.clone();
                cx.spawn(move |proxy| {
                    let _permit = permit;
                    rt.block_on(cloud::match_cloud(proxy, &params, &cfg, &stem, ticket, &services.client));
                });
            }
            AudioCopyEvent::Command(request) => {
                if self.jobs.accepts(&request.ticket) { request.handle_ui(cx, &self.params); }
                else { request.reject(); }
            }
            AudioCopyEvent::MatchDone(ticket, msg) | AudioCopyEvent::LoadFailed(ticket, msg) => {
                if self.finish(ticket) { self.status = msg.clone(); }
            }
            AudioCopyEvent::Status(ticket, msg) => {
                if self.jobs.accepts(ticket) { self.status = msg.clone(); }
            }
            AudioCopyEvent::CancelTask => {
                self.jobs.cancel(); self.busy = false; self.operation = Operation::Idle;
                self.preview.stop_and_clear(); self.status = "Stopped.".into();
            }
        });
    }
}

/// Disposable tab content binds stable editor-owned state.
pub fn audio_copy_panel(cx: &mut Context) {
    VStack::new(cx, |cx| {
        // Header: title, upload, stop-playback.
        HStack::new(cx, |cx| {
            Label::new(cx, "AUDIO COPY").class("ac-title");
            Button::new(cx, |cx| Label::new(cx, "Upload clip"))
                .on_press(|cx| cx.emit(AudioCopyEvent::PickFile))
                .class("ac-btn-primary");
            Button::new(cx, |cx| Label::new(cx, "■ Stop"))
                .on_press(|cx| cx.emit(AudioCopyEvent::StopPlayback))
                .class("ac-btn");
        })
        .class("ac-header");

        Label::new(cx, AudioCopyState::clip_info).class("ac-info");

        // Engine toggle + Separate.
        HStack::new(cx, |cx| {
            Label::new(cx, "ENGINE").class("ac-caption");
            Button::new(cx, |cx| Label::new(cx, "DSP"))
                .on_press(|cx| cx.emit(AudioCopyEvent::SetEngineMl(false)))
                .class("ac-engine")
                .toggle_class("selected", AudioCopyState::use_ml.map(|m| !*m));
            Button::new(cx, |cx| Label::new(cx, "ML"))
                .on_press(|cx| cx.emit(AudioCopyEvent::SetEngineMl(true)))
                .class("ac-engine")
                .toggle_class("selected", AudioCopyState::use_ml.map(|m| *m));

            Element::new(cx).width(Stretch(1.0)).height(Pixels(0.0));

            Button::new(cx, |cx| Label::new(cx, "Separate"))
                .on_press(|cx| cx.emit(AudioCopyEvent::Separate))
                .class("ac-btn-primary");

            // While busy, offer a cancel.
            Binding::new(cx, AudioCopyState::busy, |cx, busy| {
                if busy.get(cx) {
                    Button::new(cx, |cx| Label::new(cx, "Cancel"))
                        .on_press(|cx| cx.emit(AudioCopyEvent::CancelTask))
                        .class("ac-btn");
                }
            });
        })
        .class("ac-row");

        Label::new(cx, AudioCopyState::status).class("ac-status");

        // Stems list.
        ScrollView::new(cx, |cx| {
            // Vizia's List rebuilds by length. Also rebuild on source changes,
            // so same-length replacement lists never retain old row callbacks.
            Binding::new(
                cx,
                AudioCopyState::generation.map(|g| g.0),
                |cx, generation| {
                    let source = ClipGeneration(generation.get(cx));
                    List::new(cx, AudioCopyState::stems, move |cx, index, item| {
                        HStack::new(cx, move |cx| {
                            Label::new(cx, item.map(|s| s.label.clone())).class("ac-stemlabel");
                            Button::new(cx, |cx| Label::new(cx, "▶"))
                                .on_press(move |cx| cx.emit(AudioCopyEvent::Play(source, index)))
                                .class("ac-smallbtn");
                            Button::new(cx, |cx| Label::new(cx, "Match (Local)"))
                                .on_press(move |cx| {
                                    cx.emit(AudioCopyEvent::MatchLocal(source, index))
                                })
                                .class("ac-smallbtn-primary");
                            Button::new(cx, |cx| Label::new(cx, "AI Match"))
                                .on_press(move |cx| cx.emit(AudioCopyEvent::MatchAi(source, index)))
                                .class("ac-smallbtn");
                        })
                        .class("ac-stemrow");
                    });
                },
            );
        })
        .class("ac-list");
    })
    .class("ac-root");
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> AudioCopyState {
        AudioCopyState::new(
            Arc::new(SineParams::default()),
            PreviewPlayer::channel().0,
            Arc::new(EditorServices::default()),
        )
    }
    fn change(state: &mut AudioCopyState, event: AudioCopyEvent) {
        let mut context = Context::new();
        state.event(&mut EventContext::new(&mut context), &mut Event::new(event));
    }
    pub(super) fn clip(name: &str) -> Clip {
        Clip {
            samples: Arc::new(vec![0.1; 2048]),
            sample_rate: 16000,
            name: name.into(),
            duration_secs: 0.128,
        }
    }
    pub(super) fn stem() -> Stem {
        Stem {
            label: "Bass".into(),
            samples: Arc::new(vec![0.1; 2048]),
            sample_rate: 16000,
            kind: super::super::separate::StemKind::Harmonic,
        }
    }
    #[test]
    fn missing_clip_and_unknown_stems_leave_audio_copy_idle() {
        let mut state = state();
        change(&mut state, AudioCopyEvent::Separate);
        assert_eq!(state.status, "Upload a clip first.");
        for event in [
            AudioCopyEvent::Play(state.generation, 999),
            AudioCopyEvent::MatchLocal(state.generation, 999),
            AudioCopyEvent::MatchAi(state.generation, 999),
        ] {
            change(&mut state, event);
        }
        assert!(!state.busy);
    }
    #[test]
    fn replacing_upload_rejects_reverse_completion_and_previous_stem_commands() {
        let mut state = state();
        let old_source = state.generation;
        let old = state.begin(Operation::Separating);
        state.generation = ClipGeneration::fresh();
        let upload = state.begin(Operation::Loading);
        change(
            &mut state,
            AudioCopyEvent::ClipLoaded(upload, clip("new.wav")),
        );
        let current = state.begin(Operation::Separating);
        change(
            &mut state,
            AudioCopyEvent::StemsReady(old.clone(), vec![stem()], None),
        );
        change(
            &mut state,
            AudioCopyEvent::SeparateFailed(old.clone(), "old failure".into()),
        );
        change(&mut state, AudioCopyEvent::Status(old, "stale".into()));
        assert!(state.busy);
        assert!(state.stems_full.is_empty());
        assert!(state.clip_info.contains("new.wav"));
        change(
            &mut state,
            AudioCopyEvent::StemsReady(current, vec![stem()], None),
        );
        assert!(!state.busy);
        let status = state.status.clone();
        change(&mut state, AudioCopyEvent::Play(old_source, 0));
        change(&mut state, AudioCopyEvent::MatchLocal(old_source, 0));
        assert_eq!(state.status, status);
    }
    #[test]
    fn cancel_restart_rejects_old_match_completion_and_closing_cancels() {
        let mut state = state();
        let old = state.begin(Operation::AiMatching);
        change(&mut state, AudioCopyEvent::CancelTask);
        let current = state.begin(Operation::LocalMatching);
        change(&mut state, AudioCopyEvent::MatchDone(old, "stale".into()));
        assert!(state.busy);
        change(
            &mut state,
            AudioCopyEvent::Status(current.clone(), "progress".into()),
        );
        assert!(state.busy && current.is_current());
        change(
            &mut state,
            AudioCopyEvent::MatchDone(current.clone(), "done".into()),
        );
        assert!(!state.busy);
        let pending = state.begin(Operation::Separating);
        drop(state);
        assert!(!pending.is_current());
    }
    #[test]
    fn disposable_tab_views_preserve_root_model_and_valid_work_until_editor_close() {
        let mut context = Context::new();
        let mut state = state();
        state.clip = Some(clip("kept.wav"));
        state.stems_full = vec![stem()];
        state.stems = vec![StemView {
            label: "Bass".into(),
            index: 0,
        }];
        let pending = state.begin(Operation::Separating);
        state.build(&mut context);
        // Vizia's backend normally registers this window before view removal.
        context.windows.insert(Entity::root(), Default::default());
        let first = VStack::new(&mut context, audio_copy_panel).entity();
        context.with_current(first, |cx| {
            let visible = cx.data::<AudioCopyState>().unwrap();
            assert_eq!(visible.clip.as_ref().unwrap().name, "kept.wav");
            assert!(visible.busy);
        });
        context.remove(first);
        let second = VStack::new(&mut context, audio_copy_panel).entity();
        context.remove(second);
        let retained = context.data::<AudioCopyState>().unwrap();
        assert_eq!(retained.clip.as_ref().unwrap().name, "kept.wav");
        assert_eq!(retained.stems_full.len(), 1);
        assert!(retained.busy && pending.is_current());
        drop(context);
        assert!(!pending.is_current());
    }
}

#[cfg(test)]
#[path = "workflow_tests.rs"]
mod workflow_tests;
