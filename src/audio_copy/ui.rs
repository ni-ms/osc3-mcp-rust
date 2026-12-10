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
use crate::ui::PeakMeter;

use super::capture::{self, CaptureHandle};
use super::decode::Clip;
use super::playback::PreviewPlayer;
use super::separate::{Engine, Stem};
use super::{analyze, cloud, separate};

pub const AUDIO_COPY_STYLES: &str = r#"
    .ac-root {
        width: 1s;
        height: 1s;
        min-width: 0px;
        min-height: 0px;
        padding: 12px;
        gap: 10px;
        background-color: #eeeafa;
    }
    .ac-header { width: 1s; height: 26px; gap: 8px; alignment: center; }
    .ac-title {
        color: #261d40;
        font-size: 12px;
        font-weight: 700;
        width: 1s;
        alignment: left;
    }
    .ac-btn, .ac-btn-primary {
        height: 26px;
        corner-radius: 4px;
        font-size: 11px;
        padding-left: 12px;
        padding-right: 12px;
        alignment: center;
    }
    .ac-btn {
        background-color: #e1dcf4;
        border: 1px solid #b6accf;
        color: #362953;
    }
    .ac-btn:hover { border-color: #6241b8; }
    .ac-btn-primary {
        background-color: #6241b8;
        color: #ffffff;
    }
    .ac-btn-primary:hover { background-color: #5232a4; }
    .ac-btn-record {
        height: 26px;
        corner-radius: 4px;
        font-size: 11px;
        padding-left: 12px;
        padding-right: 12px;
        alignment: center;
        background-color: #fde8e8;
        border: 1px solid #d8a5a5;
        color: #8a1f1f;
    }
    .ac-btn-record:hover { border-color: #c03030; }
    .ac-engine {
        height: 26px;
        background-color: #e1dcf4;
        border: 1px solid #b6accf;
        corner-radius: 4px;
        color: #514664;
        font-size: 10px;
        padding-left: 10px;
        padding-right: 10px;
        alignment: center;
    }
    .ac-engine.selected { background-color: #6241b8; color: #ffffff; }
    .ac-row { width: 1s; gap: 8px; height: 26px; alignment: center; }
    .ac-caption { color: #594f6d; font-size: 10px; font-weight: 700; }
    .ac-info { width: 1s; color: #514664; font-size: 10px; height: 14px; alignment: left; }
    .ac-status { width: 1s; color: #534083; font-size: 10px; height: 14px; alignment: left; }
    .ac-error { width: 1s; color: #8a1f1f; font-size: 10px; min-height: 0px; alignment: left; }
    .ac-list {
        width: 1s;
        height: 1s;
        min-width: 0px;
        min-height: 0px;
        background-color: #faf8ff;
        border: 1px solid #b6accf;
        corner-radius: 6px;
        padding: 8px;
    }
    .ac-stemrow {
        width: 1s;
        gap: 8px;
        height: 30px;
        alignment: center;
        padding-left: 4px;
        padding-right: 4px;
    }
    .ac-stemlabel { color: #261d40; font-size: 11px; width: 1s; min-width: 0px; }
    .ac-smallbtn, .ac-smallbtn-primary {
        height: 22px;
        corner-radius: 4px;
        font-size: 10px;
        padding-left: 8px;
        padding-right: 8px;
        alignment: center;
    }
    .ac-smallbtn {
        background-color: #e1dcf4;
        border: 1px solid #b6accf;
        color: #362953;
    }
    .ac-smallbtn:hover { border-color: #6241b8; }
    .ac-smallbtn-primary {
        background-color: #6241b8;
        color: #ffffff;
    }
    .ac-smallbtn-primary:hover { background-color: #5232a4; }
    .ac-meter-bg {
        width: 120px;
        height: 8px;
        min-width: 0px;
        background-color: #d7d1ea;
        corner-radius: 4px;
    }
    .ac-meter-fill {
        height: 1s;
        min-width: 0px;
        background-color: #6241b8;
        corner-radius: 4px;
    }
    .ac-source {
        height: 26px;
        background-color: #e1dcf4;
        border: 1px solid #b6accf;
        corner-radius: 4px;
        color: #514664;
        font-size: 10px;
        padding-left: 8px;
        padding-right: 8px;
        alignment: center;
        min-width: 0px;
    }
    .ac-source:hover { border-color: #6241b8; }
    .ac-source-menu {
        background-color: #faf8ff;
        border: 1px solid #b6accf;
        corner-radius: 4px;
        padding: 4px;
        gap: 2px;
    }
    .ac-source-item {
        height: 24px;
        font-size: 10px;
        color: #362953;
        padding-left: 8px;
        padding-right: 8px;
        alignment: left;
        corner-radius: 3px;
    }
    .ac-source-item:hover { background-color: #e1dcf4; }
"#;

pub enum AudioCopyEvent {
    PickFile,
    ClipLoaded(JobTicket, Clip),
    SetEngineMl(bool),
    Separate,
    StemsReady(JobTicket, Arc<[Stem]>, Option<String>),
    Play(ClipGeneration, usize),
    StopPlayback,
    MatchLocal(ClipGeneration, usize),
    MatchAi(ClipGeneration, usize),
    JobDone(JobTicket, String),
    Command(Arc<tools::CommandRequest>),
    CancelTask,
    Status(JobTicket, String),
    SetCaptureSource(usize),
    StartRecording,
    StopRecording,
    PollCapture,
}

#[derive(Lens)]
pub struct AudioCopyState {
    params: Arc<SineParams>,
    preview: Arc<PreviewPlayer>,
    services: Arc<EditorServices>,
    jobs: JobOwner,
    generation: ClipGeneration,
    status: String,
    clip_info: String,
    use_ml: bool,
    stems: Arc<[Stem]>,
    clip: Option<Clip>,
    capture_sources: Vec<capture::CaptureSourceInfo>,
    capture_source_index: usize,
    capture: Option<CaptureHandle>,
    capture_elapsed: f32,
    capture_peak: f32,
    capture_max_secs: f32,
    capture_error: String,
    is_recording: bool,
    capture_poll_stop: Arc<std::sync::atomic::AtomicBool>,
    capture_meter: Arc<PeakMeter>,
    capture_source_label: String,
}

impl AudioCopyState {
    pub fn new(
        params: Arc<SineParams>,
        preview: Arc<PreviewPlayer>,
        services: Arc<EditorServices>,
    ) -> Self {
        let capture_sources = capture::list_sources();
        let capture_max_secs = capture::DEFAULT_MAX_SECONDS as f32;
        let capture_source_label = capture_sources
            .first()
            .map(|s| s.label.clone())
            .unwrap_or_else(|| "No source".into());
        Self {
            params,
            preview,
            services,
            jobs: JobOwner::default(),
            generation: ClipGeneration::fresh(),
            status: "Upload an audio clip or record system audio to begin.".into(),
            clip_info: String::new(),
            use_ml: false,
            stems: Arc::default(),
            clip: None,
            capture_sources,
            capture_source_index: 0,
            capture: None,
            capture_elapsed: 0.0,
            capture_peak: 0.0,
            capture_max_secs,
            capture_error: String::new(),
            is_recording: false,
            capture_poll_stop: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            capture_meter: Arc::new(PeakMeter::new()),
            capture_source_label,
        }
    }

    fn cancel(&mut self) {
        self.jobs.cancel();
        self.preview.stop_and_clear();
    }

    fn begin(&mut self) -> JobTicket {
        self.jobs.start(Some(self.generation))
    }

    fn selected_capture_source(&self) -> Option<capture::CaptureSourceInfo> {
        self.capture_sources.get(self.capture_source_index).cloned()
    }

    fn start_recording(&mut self, cx: &mut EventContext) {
        if self.capture.is_some() {
            return;
        }
        self.capture_error.clear();
        let Some(source) = self.selected_capture_source() else {
            self.capture_error = "No capture source available.".into();
            return;
        };
        let config = capture::CaptureConfig {
            source: source.id.clone(),
            max_seconds: capture::DEFAULT_MAX_SECONDS,
        };
        match capture::start_capture(config) {
            Ok(handle) => {
                self.status = format!("Recording from {}…", handle.source_label());
                self.capture_max_secs = handle.snapshot().max_secs();
                self.capture_elapsed = 0.0;
                self.capture_peak = 0.0;
                self.capture_meter.store(0.0);
                self.is_recording = true;
                self.capture_poll_stop
                    .store(false, std::sync::atomic::Ordering::Release);
                let poll_stop = self.capture_poll_stop.clone();
                self.capture = Some(handle);
                // Poll on a background thread; UI updates are lightweight.
                cx.spawn(move |proxy| {
                    while !poll_stop.load(std::sync::atomic::Ordering::Acquire) {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                        if proxy.emit(AudioCopyEvent::PollCapture).is_err() {
                            break;
                        }
                    }
                });
            }
            Err(err) => {
                self.capture_error = err;
                self.is_recording = false;
            }
        }
    }

    fn poll_capture(&mut self, cx: &mut EventContext) {
        let Some(handle) = self.capture.as_ref() else {
            return;
        };
        let snap = handle.snapshot();
        self.capture_elapsed = snap.elapsed_secs();
        self.capture_peak = snap.peak;
        self.capture_meter.store(snap.peak);
        self.capture_max_secs = snap.max_secs();
        if let Some(err) = snap.error.clone() {
            self.capture_error = err;
        }
        let should_stop = snap.done || snap.frames_captured >= snap.max_frames;
        if should_stop {
            self.finish_recording(cx, false);
        }
    }

    fn stop_recording(&mut self, cx: &mut EventContext) {
        if self.capture.is_some() {
            self.finish_recording(cx, true);
        }
    }

    fn finish_recording(&mut self, _cx: &mut EventContext, user_initiated: bool) {
        let Some(handle) = self.capture.take() else {
            return;
        };
        self.capture_poll_stop
            .store(true, std::sync::atomic::Ordering::Release);
        self.is_recording = false;
        let source_label = handle.source_label().to_string();
        match handle.stop_and_take_clip(format!("Recording ({source_label})")) {
            Ok(clip) => {
                // Feed captured audio into the exact same pipeline as an uploaded file.
                self.cancel();
                self.generation = ClipGeneration::fresh();
                self.stems = Arc::default();
                self.capture_error.clear();
                self.capture_meter.store(0.0);
                let ticket = self.begin();
                self.on_clip_loaded(&ticket, &clip);
                if user_initiated {
                    self.status = format!(
                        "Recorded {:.1}s from {}. Click Separate to isolate elements.",
                        clip.duration_secs, source_label
                    );
                } else {
                    self.status = format!(
                        "Recorded {:.1}s (max length reached) from {}. Click Separate to isolate elements.",
                        clip.duration_secs, source_label
                    );
                }
            }
            Err(err) => {
                self.capture_elapsed = 0.0;
                self.capture_peak = 0.0;
                self.capture_meter.store(0.0);
                self.capture_error = err;
                self.status = "Recording stopped.".into();
            }
        }
    }

    fn pick_file(&mut self, cx: &mut EventContext) {
        self.cancel();
        self.generation = ClipGeneration::fresh();
        self.stems = Arc::default();
        let Some(permit) = self.services.file_pickers.try_acquire() else {
            self.status =
                "Audio file dialogs are already open. Dismiss one before uploading again.".into();
            return;
        };
        let pick_file = self.services.pick_audio.clone();
        let cpu_workers = self.services.cpu_workers;
        let ticket = self.begin();
        self.status = "Choose an audio file…".into();
        cx.spawn(move |proxy| {
            let picked = pick_file();
            drop(permit);
            if !ticket.is_current() {
                return;
            }
            let Some(path) = picked else {
                let _ = proxy.emit(AudioCopyEvent::JobDone(ticket, "Upload cancelled.".into()));
                return;
            };
            let Some(_cpu_permit) = cpu_workers.try_acquire() else {
                let _ = proxy.emit(AudioCopyEvent::JobDone(
                    ticket,
                    "Audio workers are busy. Try uploading after processing finishes.".into(),
                ));
                return;
            };

            let deadline = Instant::now() + Duration::from_secs(60);
            let stopped = || ticket.stopped_by(deadline);
            let event = match super::decode::load_clip_cancellable(&path, &stopped) {
                Ok(clip) => AudioCopyEvent::ClipLoaded(ticket, clip),
                Err(e) => AudioCopyEvent::JobDone(ticket, format!("Couldn't load: {e}")),
            };
            let _ = proxy.emit(event);
        });
    }

    fn separate(&mut self, cx: &mut EventContext) {
        if self.jobs.is_active() {
            return;
        }
        let Some(clip) = self.clip.clone() else {
            self.status = "Upload a clip first.".into();
            return;
        };
        let Some(permit) = self.services.cpu_workers.try_acquire() else {
            self.status = "Audio workers are busy. Try again after processing finishes.".into();
            return;
        };
        let engine = if self.use_ml { Engine::Ml } else { Engine::Dsp };
        let ticket = self.begin();
        self.status = "Separating…".into();
        cx.spawn(move |proxy| {
            let _permit = permit;
            let deadline = Instant::now() + Duration::from_secs(120);
            let stopped = || ticket.stopped_by(deadline);
            let event = match separate::separate_cancellable(engine, &clip, &stopped) {
                Ok((stems, note)) => AudioCopyEvent::StemsReady(ticket, stems.into(), note),
                Err(e) => AudioCopyEvent::JobDone(ticket, format!("Separation failed: {e}")),
            };
            let _ = proxy.emit(event);
        });
    }

    fn match_local(&mut self, cx: &mut EventContext, stem: Stem, rt: Arc<tokio::runtime::Runtime>) {
        let Some(permit) = self.services.cpu_workers.try_acquire() else {
            self.status = "Audio workers are busy. Try again after processing finishes.".into();
            return;
        };
        let base = PresetData::capture(&self.params);
        let params = self.params.clone();
        let ticket = self.begin();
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
            let _ = proxy.emit(AudioCopyEvent::JobDone(ticket, msg));
        });
    }

    fn match_ai(&mut self, cx: &mut EventContext, stem: Stem, rt: Arc<tokio::runtime::Runtime>) {
        let cfg = (self.services.load_config)();
        if let Some(error) = cfg.readiness_error() {
            self.status = error;
            return;
        }
        let Some(permit) = self.services.network_workers.try_acquire() else {
            self.status = "AI workers are busy. Try again after a request finishes.".into();
            return;
        };
        let ticket = self.begin();
        self.status = format!("Asking the AI to match \"{}\"…", stem.label);
        let params = self.params.clone();
        let services = self.services.clone();
        cx.spawn(move |proxy| {
            let _permit = permit;
            rt.block_on(cloud::match_cloud(
                proxy,
                ticket,
                cloud::CloudMatch {
                    params: &params,
                    cfg: &cfg,
                    stem: &stem,
                    client: &services.client,
                },
            ));
        });
    }
}

impl Drop for AudioCopyState {
    fn drop(&mut self) {
        self.capture_poll_stop
            .store(true, std::sync::atomic::Ordering::Release);
        if let Some(handle) = self.capture.take() {
            handle.request_stop();
        }
        self.cancel();
    }
}

impl AudioCopyState {
    fn on_clip_loaded(&mut self, ticket: &JobTicket, clip: &Clip) {
        if !self.jobs.finish(ticket) {
            return;
        }
        self.clip_info = format!(
            "{} · {:.1}s · {} Hz",
            clip.name, clip.duration_secs, clip.sample_rate
        );
        self.clip = Some(clip.clone());
        self.stems = Arc::default();
        self.status = "Loaded. Click Separate to isolate the elements.".into();
    }

    fn on_stems_ready(&mut self, ticket: &JobTicket, stems: &Arc<[Stem]>, note: &Option<String>) {
        if !self.jobs.finish(ticket) {
            return;
        }
        self.stems = stems.clone();
        self.status = match note {
            Some(n) => format!("Found {} stems. {n}", stems.len()),
            None => format!("Found {} stems. Play one, then Match it.", stems.len()),
        };
    }

    fn on_play(&mut self, source: ClipGeneration, index: usize) {
        if source != self.generation {
            return;
        }
        if let Some(stem) = self.stems.get(index) {
            self.status = match self
                .preview
                .audition(stem.samples.clone(), stem.sample_rate)
            {
                Ok(_) => format!("▶ {}", stem.label),
                Err(_) => "Preview commands are busy. Try Play again.".into(),
            };
        }
    }

    fn on_stop_playback(&mut self) {
        if self.preview.stop().is_err() {
            self.status = "Preview commands are busy. Try Stop again.".into();
        }
    }

    fn on_match(&mut self, cx: &mut EventContext, source: ClipGeneration, index: usize, ai: bool) {
        if self.jobs.is_active() || source != self.generation {
            return;
        }
        let Some(stem) = self.stems.get(index).cloned() else {
            return;
        };
        let Some(runtime) = self.services.runtime.clone() else {
            self.status = "Async runtime unavailable.".into();
            return;
        };
        if ai {
            self.match_ai(cx, stem, runtime);
        } else {
            self.match_local(cx, stem, runtime);
        }
    }

    fn on_command(&mut self, cx: &mut EventContext, request: &Arc<tools::CommandRequest>) {
        if self.jobs.accepts(&request.ticket) {
            request.handle_ui(cx, &self.params);
        } else {
            request.reject();
        }
    }

    fn on_job_done(&mut self, ticket: &JobTicket, msg: &str) {
        if self.jobs.finish(ticket) {
            self.status = msg.to_owned();
        }
    }

    fn on_status(&mut self, ticket: &JobTicket, msg: &str) {
        if self.jobs.accepts(ticket) {
            self.status = msg.to_owned();
        }
    }

    fn on_cancel(&mut self) {
        self.cancel();
        self.status = "Stopped.".into();
    }
}

impl Model for AudioCopyState {
    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|ev: &AudioCopyEvent, _meta| match ev {
            AudioCopyEvent::PickFile => self.pick_file(cx),
            AudioCopyEvent::ClipLoaded(ticket, clip) => self.on_clip_loaded(ticket, clip),
            AudioCopyEvent::SetEngineMl(use_ml) => self.use_ml = *use_ml,
            AudioCopyEvent::Separate => self.separate(cx),
            AudioCopyEvent::StemsReady(ticket, stems, note) => {
                self.on_stems_ready(ticket, stems, note)
            }
            AudioCopyEvent::Play(source, index) => self.on_play(*source, *index),
            AudioCopyEvent::StopPlayback => self.on_stop_playback(),
            AudioCopyEvent::MatchLocal(source, index) => self.on_match(cx, *source, *index, false),
            AudioCopyEvent::MatchAi(source, index) => self.on_match(cx, *source, *index, true),
            AudioCopyEvent::JobDone(ticket, msg) => self.on_job_done(ticket, msg),
            AudioCopyEvent::Command(request) => self.on_command(cx, request),
            AudioCopyEvent::CancelTask => self.on_cancel(),
            AudioCopyEvent::Status(ticket, msg) => self.on_status(ticket, msg),
            AudioCopyEvent::SetCaptureSource(index) => {
                if !self.is_recording {
                    self.capture_source_index = *index;
                    if let Some(src) = self.capture_sources.get(*index) {
                        self.capture_source_label = src.label.clone();
                    }
                    self.capture_error.clear();
                }
            }
            AudioCopyEvent::StartRecording => self.start_recording(cx),
            AudioCopyEvent::StopRecording => self.stop_recording(cx),
            AudioCopyEvent::PollCapture => self.poll_capture(cx),
        });
    }
}

/// Disposable tab content binds stable editor-owned state.
pub fn audio_copy_panel(cx: &mut Context) {
    VStack::new(cx, |cx| {
        HStack::new(cx, |cx| {
            Label::new(cx, "AUDIO COPY").class("ac-title");
            Button::new(cx, |cx| Label::new(cx, "Upload clip"))
                .on_press(|cx| cx.emit(AudioCopyEvent::PickFile))
                .class("ac-btn-primary");
            Button::new(cx, |cx| Label::new(cx, "■ Stop preview"))
                .on_press(|cx| cx.emit(AudioCopyEvent::StopPlayback))
                .class("ac-btn");
        })
        .class("ac-header");

        HStack::new(cx, |cx| {
            Label::new(cx, "RECORD").class("ac-caption");
            Binding::new(cx, AudioCopyState::is_recording, |cx, recording| {
                if recording.get(cx) {
                    Button::new(cx, |cx| Label::new(cx, "■ Stop"))
                        .on_press(|cx| cx.emit(AudioCopyEvent::StopRecording))
                        .class("ac-btn-record");
                } else {
                    Button::new(cx, |cx| Label::new(cx, "● Record"))
                        .on_press(|cx| cx.emit(AudioCopyEvent::StartRecording))
                        .class("ac-btn-primary");
                }
            });

            Label::new(
                cx,
                AudioCopyState::capture_elapsed.map(|s| format!("{s:04.1}s")),
            )
            .class("ac-info")
            .width(Pixels(42.0));

            Label::new(cx, "/").class("ac-caption").width(Pixels(8.0));
            Label::new(
                cx,
                AudioCopyState::capture_max_secs.map(|s| format!("{s:.0}s max")),
            )
            .class("ac-info")
            .width(Pixels(52.0));

            {
                let meter = AudioCopyState::capture_meter.get(cx);
                crate::ui::meter::Meter::new(cx, meter)
                    .width(Pixels(120.0))
                    .height(Pixels(8.0));
            }

            Label::new(cx, "SOURCE").class("ac-caption");
            Dropdown::new(
                cx,
                |cx| {
                    Button::new(cx, |cx| {
                        HStack::new(cx, |cx| {
                            Label::new(cx, AudioCopyState::capture_source_label)
                                .font_size(10.0)
                                .color(Color::rgb(54, 41, 83))
                                .text_wrap(false);
                            Label::new(cx, "▼")
                                .font_size(8.0)
                                .color(Color::rgb(81, 70, 100));
                        })
                        .gap(Pixels(6.0))
                        .alignment(Alignment::Center)
                        .padding_left(Pixels(8.0))
                        .padding_right(Pixels(8.0))
                    })
                    .class("ac-source")
                    .width(Pixels(260.0))
                    .on_press(|cx| cx.emit(PopupEvent::Switch));
                },
                |cx| {
                    let items = AudioCopyState::capture_sources.get(cx);
                    VStack::new(cx, |cx| {
                        for (index, source) in items.into_iter().enumerate() {
                            let label = source.label.clone();
                            Button::new(cx, move |cx| {
                                Label::new(cx, &label)
                                    .font_size(10.0)
                                    .color(Color::rgb(54, 41, 83))
                            })
                            .class("ac-source-item")
                            .width(Stretch(1.0))
                            .on_press(move |cx| {
                                cx.emit(AudioCopyEvent::SetCaptureSource(index));
                                cx.emit(PopupEvent::Close);
                            });
                        }
                    })
                    .class("ac-source-menu")
                    .width(Pixels(320.0));
                },
            )
            .width(Pixels(260.0));
        })
        .class("ac-row");

        Binding::new(cx, AudioCopyState::capture_error, |cx, err| {
            let msg = err.get(cx);
            if !msg.is_empty() {
                Label::new(cx, &msg).class("ac-error");
            }
        });

        Label::new(cx, AudioCopyState::clip_info).class("ac-info");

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

            Binding::new(
                cx,
                AudioCopyState::jobs.map(JobOwner::is_active),
                |cx, busy| {
                    if busy.get(cx) {
                        Button::new(cx, |cx| Label::new(cx, "Cancel"))
                            .on_press(|cx| cx.emit(AudioCopyEvent::CancelTask))
                            .class("ac-btn");
                    }
                },
            );
        })
        .class("ac-row");

        Label::new(cx, AudioCopyState::status).class("ac-status");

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
        assert!(!state.jobs.is_active());
    }
    #[test]

    fn replacing_upload_rejects_reverse_completion_and_previous_stem_commands() {
        let mut state = state();
        let old_source = state.generation;
        let old = state.begin();
        state.generation = ClipGeneration::fresh();
        let upload = state.begin();
        change(
            &mut state,
            AudioCopyEvent::ClipLoaded(upload, clip("new.wav")),
        );
        let current = state.begin();
        change(
            &mut state,
            AudioCopyEvent::StemsReady(old.clone(), Arc::from([stem()]), None),
        );
        change(
            &mut state,
            AudioCopyEvent::JobDone(old.clone(), "old failure".into()),
        );
        change(&mut state, AudioCopyEvent::Status(old, "stale".into()));
        assert!(state.jobs.is_active());
        assert!(state.stems.is_empty());
        assert!(state.clip_info.contains("new.wav"));
        change(
            &mut state,
            AudioCopyEvent::StemsReady(current, Arc::from([stem()]), None),
        );
        assert!(!state.jobs.is_active());
        let status = state.status.clone();
        change(&mut state, AudioCopyEvent::Play(old_source, 0));
        change(&mut state, AudioCopyEvent::MatchLocal(old_source, 0));
        assert_eq!(state.status, status);
    }
    #[test]

    fn cancel_restart_rejects_old_match_completion_and_closing_cancels() {
        let mut state = state();
        let old = state.begin();
        change(&mut state, AudioCopyEvent::CancelTask);
        let current = state.begin();
        change(&mut state, AudioCopyEvent::JobDone(old, "stale".into()));
        assert!(state.jobs.is_active());
        change(
            &mut state,
            AudioCopyEvent::Status(current.clone(), "progress".into()),
        );
        assert!(state.jobs.is_active() && current.is_current());
        change(
            &mut state,
            AudioCopyEvent::JobDone(current.clone(), "done".into()),
        );
        assert!(!state.jobs.is_active());
        let pending = state.begin();
        drop(state);
        assert!(!pending.is_current());
    }
    #[test]

    fn disposable_tab_views_preserve_root_model_and_valid_work_until_editor_close() {
        let mut context = Context::new();
        let mut state = state();
        state.clip = Some(clip("kept.wav"));
        state.stems = Arc::from([stem()]);
        let pending = state.begin();
        state.build(&mut context);
        // Vizia's backend normally registers this window before view removal.
        context.windows.insert(Entity::root(), Default::default());
        let first = VStack::new(&mut context, audio_copy_panel).entity();
        context.with_current(first, |cx| {
            let visible = cx.data::<AudioCopyState>().unwrap();
            assert_eq!(visible.clip.as_ref().unwrap().name, "kept.wav");
            assert!(visible.jobs.is_active());
        });
        context.remove(first);
        let second = VStack::new(&mut context, audio_copy_panel).entity();
        context.remove(second);
        let retained = context.data::<AudioCopyState>().unwrap();
        assert_eq!(retained.clip.as_ref().unwrap().name, "kept.wav");
        assert_eq!(retained.stems.len(), 1);
        assert!(retained.jobs.is_active() && pending.is_current());
        drop(context);
        assert!(!pending.is_current());
    }
}

#[cfg(test)]
#[path = "workflow_tests.rs"]
mod workflow_tests;
