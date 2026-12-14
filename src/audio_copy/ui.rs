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
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use vizia_plug::vizia::prelude::*;
use vizia_plug::vizia::vg;

use crate::SineParams;
use crate::ui::PeakMeter;

use super::capture::{self, CaptureHandle};
use super::decode::Clip;
use super::playback::PreviewPlayer;
use super::separate::{Engine, Stem};
use super::waveform::{self, Peak, TrimRange};
use super::{analyze, cloud, separate};

pub const AUDIO_COPY_STYLES: &str = r#"
    .ac-root {
        width: 1s;
        height: 1s;
        min-width: 0px;
        min-height: 0px;
        padding-top: 12px; padding-right: 14px; padding-bottom: 12px; padding-left: 14px;
        gap: 10px;
        background-color: #FFFFFF;
        border: 1px solid #D9DCE6;
        corner-radius: 8px;
        box-shadow: 0 1px 2px rgba(20, 24, 40, 0.04);
    }
    .ac-header { width: 1s; height: 28px; gap: 8px; alignment: center; min-width: 0px; }
    .ac-title {
        color: #1F2433;
        font-size: 12px;
        font-weight: 800;
        width: 1s;
        min-width: 0px;
        alignment: left;
        text-transform: uppercase;
    }
    .ac-btn, .ac-btn-primary, .ac-btn-record {
        height: 28px;
        corner-radius: 5px;
        font-size: 10px;
        font-weight: 700;
        padding-left: 10px;
        padding-right: 10px;
        alignment: center;
    }
    .ac-btn {
        background-color: #F7F8FB;
        border: 1px solid #D6DAE5;
        color: #4A5264;
    }
    .ac-btn:hover { border-color: #4B63D6; color: #4B63D6; }
    .ac-btn-primary {
        background-color: #4B63D6;
        color: #ffffff;
        border: 1px solid #4B63D6;
    }
    .ac-btn-primary:hover { background-color: #3F56C4; }
    .ac-btn-record {
        background-color: #FBECEE;
        border: 1px solid #F0D0D4;
        color: #B84A58;
    }
    .ac-btn-record:hover { border-color: #D95C6A; }
    .ac-toolbar { width: 1s; min-width: 0px; height: 30px; gap: 8px; alignment: center; }
    .ac-toolbar-group { height: 30px; gap: 6px; alignment: center; min-width: 0px; }
    .ac-caption { color: #6A7184; font-size: 10px; font-weight: 700; }
    .ac-info { color: #5F677A; font-size: 10px; min-width: 0px; }
    .ac-status { width: 1s; color: #5F677A; font-size: 10px; min-height: 14px; alignment: left; }
    .ac-error { width: 1s; color: #B84A58; font-size: 10px; min-height: 0px; alignment: left; }
    .ac-wave-card {
        width: 1s;
        height: 1s;
        min-width: 0px;
        min-height: 120px;
        background-color: #F6F7FB;
        border: 1px solid #DEE2EC;
        corner-radius: 6px;
        padding: 10px;
        gap: 6px;
    }
    .ac-wave-meta { width: 1s; height: 16px; gap: 10px; alignment: center; min-width: 0px; }
    .ac-wave-meta label { color: #5F677A; font-size: 10px; }
    .ac-wave-view {
        width: 1s;
        height: 1s;
        min-width: 0px;
        min-height: 72px;
        background-color: #F6F7FB;
        corner-radius: 4px;
    }
    .ac-empty { color: #848B9A; font-size: 11px; }
    .ac-bottom { width: 1s; min-width: 0px; height: 30px; gap: 8px; alignment: center; }
    .ac-engine {
        height: 26px;
        background-color: #F7F8FB;
        border: 1px solid #D6DAE5;
        corner-radius: 4px;
        color: #5F677A;
        font-size: 10px;
        padding-left: 10px;
        padding-right: 10px;
        alignment: center;
    }
    .ac-engine.selected { background-color: #E9EDFA; color: #4B63D6; border-color: #C9D3F2; }
    .ac-source {
        height: 26px;
        background-color: #F7F8FB;
        border: 1px solid #D6DAE5;
        corner-radius: 5px;
        color: #5F677A;
        font-size: 10px;
        padding-left: 8px;
        padding-right: 8px;
        alignment: center;
        min-width: 0px;
    }
    .ac-source:hover { border-color: #4B63D6; }
    .ac-source-menu {
        background-color: #FFFFFF;
        border: 1px solid #D6DAE5;
        corner-radius: 6px;
        padding: 4px;
        gap: 2px;
        box-shadow: 0 4px 12px rgba(20,24,40,.08);
    }
    .ac-source-item {
        height: 24px;
        font-size: 10px;
        color: #3F4658;
        padding-left: 8px;
        padding-right: 8px;
        alignment: left;
        corner-radius: 3px;
    }
    .ac-source-item:hover { background-color: #E9EDFA; color: #4B63D6; }
    .ac-list { width: 1s; max-height: 140px; min-width: 0px; min-height: 0px; gap: 2px; }
    .ac-stemrow { width: 1s; gap: 8px; height: 28px; alignment: center; padding-left: 4px; padding-right: 4px; }
    .ac-stemlabel { color: #1F2433; font-size: 11px; width: 1s; min-width: 0px; }
    .ac-smallbtn, .ac-smallbtn-primary {
        height: 22px;
        corner-radius: 4px;
        font-size: 10px;
        padding-left: 8px;
        padding-right: 8px;
        alignment: center;
    }
    .ac-smallbtn {
        background-color: #F7F8FB;
        border: 1px solid #D6DAE5;
        color: #4A5264;
    }
    .ac-smallbtn:hover { border-color: #4B63D6; color: #4B63D6; }
    .ac-smallbtn-primary { background-color: #4B63D6; color: #ffffff; }
    .ac-smallbtn-primary:hover { background-color: #3F56C4; }
"#;

pub enum AudioCopyEvent {
    PickFile,
    ClipLoaded(JobTicket, Clip),
    SetEngineMl(bool),
    Separate,
    StemsReady(JobTicket, Arc<[Stem]>, Option<String>),
    Play(ClipGeneration, usize),
    StopPlayback,
    ToggleClipPlayback,
    MatchLocal(ClipGeneration, usize),
    MatchAi(ClipGeneration, usize),
    JobDone(JobTicket, String),
    Command(Arc<tools::CommandRequest>),
    CancelTask,
    Status(JobTicket, String),
    SetCaptureSource(usize),
    /// Enumerate input devices (first time the source menu opens).
    LoadSources,
    SourcesLoaded(Vec<capture::CaptureSourceInfo>),
    StartRecording,
    StopRecording,
    PollCapture,
    PollPreview,
    SetTrimStartSamples(usize),
    SetTrimEndSamples(usize),
    ResetTrim,
    /// Discard the loaded or recorded clip and its stems.
    ClearClip,
}

/// Shown when a system-audio recording is exact digital silence, which is
/// what macOS delivers when the launching app lacks permission.
const SYSTEM_AUDIO_SILENT_HINT: &str = "No system audio is reaching ToneMorph. macOS only shares it with apps you allow: open System Settings > Privacy & Security > Screen & System Audio Recording, add the app you launched ToneMorph from (e.g. RustRover, Terminal, or your DAW) under System Audio Recording Only, then quit and reopen that app.";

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
    trim: TrimRange,
    peaks: Arc<Vec<Peak>>,
    previewing_clip: bool,
    preview_playing: bool,
    preview_position: usize,
    preview_poll_stop: Arc<AtomicBool>,
    trim_label: String,
    capture_sources: Vec<capture::CaptureSourceInfo>,
    sources_requested: bool,
    capture_source_index: usize,
    capture: Option<CaptureHandle>,
    capture_elapsed: f32,
    capture_peak: f32,
    capture_max_secs: f32,
    capture_error: String,
    is_recording: bool,
    capture_poll_stop: Arc<AtomicBool>,
    capture_meter: Arc<PeakMeter>,
    capture_source_label: String,
}

impl AudioCopyState {
    pub fn new(
        params: Arc<SineParams>,
        preview: Arc<PreviewPlayer>,
        services: Arc<EditorServices>,
    ) -> Self {
        let capture_sources = capture::initial_sources();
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
            trim: TrimRange::full(0),
            peaks: Arc::new(Vec::new()),
            previewing_clip: false,
            preview_playing: false,
            preview_position: 0,
            preview_poll_stop: Arc::new(AtomicBool::new(true)),
            trim_label: "Start 0.00s  End 0.00s  Len 0.00s".into(),
            capture_sources,
            sources_requested: false,
            capture_source_index: 0,
            capture: None,
            capture_elapsed: 0.0,
            capture_peak: 0.0,
            capture_max_secs,
            capture_error: String::new(),
            is_recording: false,
            capture_poll_stop: Arc::new(AtomicBool::new(true)),
            capture_meter: Arc::new(PeakMeter::new()),
            capture_source_label,
        }
    }

    fn cancel(&mut self) {
        self.jobs.cancel();
        self.preview.stop_and_clear();
        self.preview_playing = false;
        self.preview_position = 0;
        self.previewing_clip = false;
        self.preview_poll_stop.store(true, Ordering::Release);
    }

    fn begin(&mut self) -> JobTicket {
        self.jobs.start(Some(self.generation))
    }

    fn selected_capture_source(&self) -> Option<capture::CaptureSourceInfo> {
        self.capture_sources.get(self.capture_source_index).cloned()
    }

    fn trimmed_clip(&self) -> Option<Clip> {
        let clip = self.clip.as_ref()?;
        let trim = self.trim.clamped(clip.samples.len(), waveform::min_trim_len(clip.sample_rate));
        let samples = waveform::trimmed_samples(&clip.samples, trim);
        if samples.is_empty() {
            return None;
        }
        if samples.len() == clip.samples.len() {
            return Some(clip.clone());
        }
        Some(Clip {
            side: clip.side.as_ref().map(|v| Arc::new(waveform::trimmed_samples(v, trim).to_vec())),
            samples: Arc::new(samples.to_vec()),
            sample_rate: clip.sample_rate,
            name: clip.name.clone(),
            duration_secs: trim.duration_secs(clip.sample_rate),
        })
    }

    fn start_preview_poll(&mut self, cx: &mut EventContext) {
        self.preview_poll_stop.store(true, Ordering::Release);
        let stop = Arc::new(AtomicBool::new(false));
        self.preview_poll_stop = stop.clone();
        cx.spawn(move |proxy| {
            while !stop.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(40));
                if proxy.emit(AudioCopyEvent::PollPreview).is_err() {
                    break;
                }
            }
        });
    }

    fn sync_preview_state(&mut self) {
        self.preview_playing = self.preview.is_playing();
        self.preview_position = self.preview.position_samples();
        if !self.preview_playing {
            self.preview_poll_stop.store(true, Ordering::Release);
        }
    }

    fn update_trim_label(&mut self) {
        let (sr, total) = self
            .clip
            .as_ref()
            .map(|c| (c.sample_rate, c.samples.len()))
            .unwrap_or((1, 0));
        let trim = self.trim.clamped(total, waveform::min_trim_len(sr));
        self.trim_label = if total == 0 {
            "Start 0.00s  End 0.00s  Len 0.00s".to_string()
        } else {
            format!(
                "Start {:.2}s  End {:.2}s  Len {:.2}s",
                trim.start_secs(sr),
                trim.end_secs(sr),
                trim.duration_secs(sr)
            )
        };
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
                self.capture_poll_stop.store(false, Ordering::Release);
                let poll_stop = self.capture_poll_stop.clone();
                self.capture = Some(handle);
                cx.spawn(move |proxy| {
                    while !poll_stop.load(Ordering::Acquire) {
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
        // macOS gives an unauthorised system tap pure digital silence rather
        // than an error. After 3 s of exact zeros, say how to fix it.
        if self.capture_error.is_empty()
            && snap.peak == 0.0
            && snap.elapsed_secs() > 3.0
            && self.selected_capture_source().is_some_and(|s| s.id == capture::CaptureSourceId::SystemTap)
        {
            self.capture_error = SYSTEM_AUDIO_SILENT_HINT.into();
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
        self.capture_poll_stop.store(true, Ordering::Release);
        self.is_recording = false;
        let source_label = handle.source_label().to_string();
        match handle.stop_and_take_clip(format!("Recording ({source_label})")) {
            Ok(clip) => {
                let silent = clip.samples.iter().all(|s| *s == 0.0);
                if silent && source_label.contains("System Audio") {
                    self.capture_elapsed = 0.0;
                    self.capture_peak = 0.0;
                    self.capture_meter.store(0.0);
                    self.capture_error = SYSTEM_AUDIO_SILENT_HINT.into();
                    self.status = "Recording was completely silent.".into();
                    return;
                }
                self.cancel();
                self.generation = ClipGeneration::fresh();
                self.stems = Arc::default();
                self.capture_error.clear();
                self.capture_meter.store(0.0);
                let ticket = self.begin();
                self.on_clip_loaded(&ticket, &clip);
                if user_initiated {
                    self.status = format!(
                        "Recorded {:.1}s from {}. Trim if needed, then Separate.",
                        clip.duration_secs, source_label
                    );
                } else {
                    self.status = format!(
                        "Recorded {:.1}s (max length reached) from {}. Trim if needed, then Separate.",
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
        let Some(clip) = self.trimmed_clip() else {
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
        self.capture_poll_stop.store(true, Ordering::Release);
        self.preview_poll_stop.store(true, Ordering::Release);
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
        let peak = clip.samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        let peak_db_str = if peak > 0.0 {
            format!("{:.1} dBFS", 20.0 * peak.log10())
        } else {
            "-inf dBFS".to_string()
        };
        self.clip_info = format!(
            "{} · {:.1}s · {} Hz · peak {}",
            clip.name, clip.duration_secs, clip.sample_rate, peak_db_str
        );
        self.trim = TrimRange::full(clip.samples.len());
        self.peaks = Arc::new(waveform::compute_peaks(&clip.samples, 512));
        self.clip = Some(clip.clone());
        self.stems = Arc::default();
        self.previewing_clip = false;
        self.preview_playing = false;
        self.preview_position = 0;
        self.update_trim_label();
        self.status = "Clip ready. Trim if needed, then play or Separate.".into();
    }

    fn clear_clip(&mut self) {
        if self.is_recording {
            return;
        }
        if self.previewing_clip {
            let _ = self.preview.stop();
        }
        self.cancel();
        self.generation = ClipGeneration::fresh();
        self.clip = None;
        self.clip_info.clear();
        self.peaks = Arc::new(Vec::new());
        self.trim = TrimRange::full(0);
        self.stems = Arc::default();
        self.previewing_clip = false;
        self.preview_playing = false;
        self.preview_position = 0;
        self.capture_elapsed = 0.0;
        self.update_trim_label();
        self.status = "Upload an audio clip or record system audio to begin.".into();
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

    fn on_play_stem(&mut self, source: ClipGeneration, index: usize) {
        if source != self.generation {
            return;
        }
        if let Some(stem) = self.stems.get(index) {
            self.previewing_clip = false;
            let request = if stem.kind == separate::StemKind::Full {
                let side = self.trimmed_clip().and_then(|clip| clip.side);
                self.preview.audition_stereo(stem.samples.clone(), side, stem.sample_rate)
            } else {
                self.preview.audition(stem.samples.clone(), stem.sample_rate)
            };
            self.status = match request {
                Ok(_) => {
                    self.preview_playing = true;
                    self.preview_position = 0;
                    format!("▶ {}", stem.label)
                }
                Err(_) => "Preview commands are busy. Try Play again.".into(),
            };
        }
    }

    fn on_toggle_clip_playback(&mut self, cx: &mut EventContext) {
        let Some(clip) = self.trimmed_clip() else {
            self.status = "Upload a clip first.".into();
            return;
        };
        if self.previewing_clip && self.preview.is_playing() {
            if self.preview.pause().is_ok() {
                self.preview_playing = false;
                self.status = "Paused.".into();
            } else {
                self.status = "Preview commands are busy. Try again.".into();
            }
            return;
        }
        if self.previewing_clip && !self.preview.is_playing() && self.preview_position > 0 {
            // Resume if we paused mid-clip and position is still within the same selection.
            if self.preview.clip_len_samples() == clip.samples.len() {
                if self.preview.resume().is_ok() {
                    self.preview_playing = true;
                    self.status = "Playing selection…".into();
                    self.start_preview_poll(cx);
                    return;
                }
            }
        }
        // Start playing the trimmed selection.
        match self.preview.audition_stereo(clip.samples, clip.side, clip.sample_rate) {
            Ok(_) => {
                self.previewing_clip = true;
                self.preview_playing = true;
                self.preview_position = 0;
                self.status = "Playing selection…".into();
                self.start_preview_poll(cx);
            }
            Err(_) => self.status = "Preview commands are busy. Try Play again.".into(),
        }
    }

    fn on_stop_playback(&mut self) {
        if self.preview.stop().is_err() {
            self.status = "Preview commands are busy. Try Stop again.".into();
        } else {
            self.preview_playing = false;
            self.status = "Stopped.".into();
        }
        self.preview_poll_stop.store(true, Ordering::Release);
    }

    fn on_poll_preview(&mut self) {
        self.sync_preview_state();
        // If playback finished naturally, keep the playhead at end for a moment then reset.
        if !self.preview_playing && self.previewing_clip {
            // leave position as-is (0 means ended/reset)
        }
    }

    fn set_trim_start(&mut self, start: usize) {
        let Some(clip) = self.clip.as_ref() else { return; };
        let min_len = waveform::min_trim_len(clip.sample_rate);
        self.trim = TrimRange { start, end: self.trim.end }.clamped(clip.samples.len(), min_len);
        self.update_trim_label();
        if self.previewing_clip {
            let _ = self.preview.stop();
            self.preview_playing = false;
            self.previewing_clip = false;
            self.preview_position = 0;
        }
    }

    fn set_trim_end(&mut self, end: usize) {
        let Some(clip) = self.clip.as_ref() else { return; };
        let min_len = waveform::min_trim_len(clip.sample_rate);
        self.trim = TrimRange { start: self.trim.start, end }.clamped(clip.samples.len(), min_len);
        self.update_trim_label();
        if self.previewing_clip {
            let _ = self.preview.stop();
            self.preview_playing = false;
            self.previewing_clip = false;
            self.preview_position = 0;
        }
    }

    fn reset_trim(&mut self) {
        let Some(clip) = self.clip.as_ref() else { return; };
        self.trim = TrimRange::full(clip.samples.len());
        self.update_trim_label();
        if self.previewing_clip {
            let _ = self.preview.stop();
            self.preview_playing = false;
            self.previewing_clip = false;
            self.preview_position = 0;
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
            AudioCopyEvent::Play(source, index) => self.on_play_stem(*source, *index),
            AudioCopyEvent::StopPlayback => self.on_stop_playback(),
            AudioCopyEvent::ToggleClipPlayback => self.on_toggle_clip_playback(cx),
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
            AudioCopyEvent::LoadSources => {
                if !self.sources_requested {
                    self.sources_requested = true;
                    cx.spawn(|proxy| {
                        let _ = proxy.emit(AudioCopyEvent::SourcesLoaded(capture::list_sources()));
                    });
                }
            }
            AudioCopyEvent::SourcesLoaded(sources) => {
                if !self.is_recording && !sources.is_empty() {
                    let current = self.capture_sources.get(self.capture_source_index).map(|s| s.id.clone());
                    self.capture_sources = sources.clone();
                    self.capture_source_index = current
                        .and_then(|id| self.capture_sources.iter().position(|s| s.id == id))
                        .unwrap_or(0);
                    self.capture_source_label = self.capture_sources[self.capture_source_index].label.clone();
                }
            }
            AudioCopyEvent::StartRecording => self.start_recording(cx),
            AudioCopyEvent::StopRecording => self.stop_recording(cx),
            AudioCopyEvent::PollCapture => self.poll_capture(cx),
            AudioCopyEvent::PollPreview => self.on_poll_preview(),
            AudioCopyEvent::SetTrimStartSamples(v) => self.set_trim_start(*v),
            AudioCopyEvent::SetTrimEndSamples(v) => self.set_trim_end(*v),
            AudioCopyEvent::ResetTrim => self.reset_trim(),
            AudioCopyEvent::ClearClip => self.clear_clip(),
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragHandle {
    Start,
    End,
}

struct WaveformView {
    dragging: Option<DragHandle>,
}

impl WaveformView {
    fn new(cx: &mut Context) -> Handle<'_, Self> {
        Self { dragging: None }
            // Redraw when the drawn state changes. Do not start a vizia timer
            // here: with another timer (the output meter) already running,
            // `start_timer` spins forever in `modify_timer` and freezes the UI.
            .build(cx, |_| {})
            .class("ac-wave-view")
            .bind(AudioCopyState::peaks.map(|p| p.len()), |mut h, _| h.needs_redraw())
            .bind(AudioCopyState::trim.map(|t| (t.start, t.end)), |mut h, _| h.needs_redraw())
            .bind(AudioCopyState::preview_position, |mut h, _| h.needs_redraw())
            .bind(AudioCopyState::preview_playing, |mut h, _| h.needs_redraw())
            .bind(AudioCopyState::generation.map(|g| g.0), |mut h, _| h.needs_redraw())
    }

    fn sample_to_x(x: f32, w: f32, sample: usize, total: usize) -> f32 {
        if total == 0 { return x; }
        x + (sample as f32 / total as f32) * w
    }

    fn x_to_sample(x: f32, w: f32, mouse_x: f32, total: usize) -> usize {
        if total == 0 { return 0; }
        let t = ((mouse_x - x) / w).clamp(0.0, 1.0);
        ((t * total as f32).round() as usize).min(total)
    }
}

impl View for WaveformView {
    fn element(&self) -> Option<&'static str> {
        Some("waveform")
    }

    fn event(&mut self, cx: &mut EventContext, event: &mut Event) {
        event.map(|window_event, meta| match window_event {
            WindowEvent::MouseDown(MouseButton::Left) => {
                let b = cx.bounds();
                let (bx, bw) = (b.x, b.w.max(1.0));
                let (total, trim) = {
                    let Some(state) = cx.data::<AudioCopyState>() else { return; };
                    let total = state.clip.as_ref().map(|c| c.samples.len()).unwrap_or(0);
                    (total, state.trim)
                };
                if total == 0 { return; }
                let mx = cx.mouse().cursor_x;
                let start_x = Self::sample_to_x(bx, bw, trim.start, total);
                let end_x = Self::sample_to_x(bx, bw, trim.end, total);
                let dist_start = (mx - start_x).abs();
                let dist_end = (mx - end_x).abs();
                let handle = if dist_start <= dist_end && dist_start < 10.0 {
                    DragHandle::Start
                } else if dist_end < 10.0 {
                    DragHandle::End
                } else if dist_start < dist_end {
                    DragHandle::Start
                } else {
                    DragHandle::End
                };
                self.dragging = Some(handle);
                let sample = Self::x_to_sample(bx, bw, mx, total);
                match handle {
                    DragHandle::Start => cx.emit(AudioCopyEvent::SetTrimStartSamples(sample)),
                    DragHandle::End => cx.emit(AudioCopyEvent::SetTrimEndSamples(sample)),
                }
                cx.capture();
                cx.set_active(true);
                meta.consume();
            }
            WindowEvent::MouseMove(_, _) => {
                let Some(handle) = self.dragging else { return; };
                let b = cx.bounds();
                let (bx, bw) = (b.x, b.w.max(1.0));
                let total = {
                    let Some(state) = cx.data::<AudioCopyState>() else { return; };
                    state.clip.as_ref().map(|c| c.samples.len()).unwrap_or(0)
                };
                if total == 0 { return; }
                let mx = cx.mouse().cursor_x;
                let sample = Self::x_to_sample(bx, bw, mx, total);
                match handle {
                    DragHandle::Start => cx.emit(AudioCopyEvent::SetTrimStartSamples(sample)),
                    DragHandle::End => cx.emit(AudioCopyEvent::SetTrimEndSamples(sample)),
                }
                meta.consume();
            }
            WindowEvent::MouseUp(MouseButton::Left) => {
                if self.dragging.is_some() {
                    self.dragging = None;
                    cx.release();
                    cx.set_active(false);
                    meta.consume();
                }
            }
            _ => {}
        });
    }

    fn draw(&self, cx: &mut DrawContext, canvas: &Canvas) {
        let bounds = cx.bounds();
        if bounds.w <= 2.0 || bounds.h <= 2.0 {
            return;
        }
        let Some(state) = cx.data::<AudioCopyState>() else { return; };
        let peaks = state.peaks.clone();
        let total = state.clip.as_ref().map(|c| c.samples.len()).unwrap_or(0);
        let trim = state.trim;
        let playhead = if state.previewing_clip { state.preview_position } else { usize::MAX };
        let playing = state.preview_playing && state.previewing_clip;

        // background
        let mut bg = vg::Paint::default();
        bg.set_style(vg::PaintStyle::Fill);
        bg.set_color(vg::Color::from_argb(255, 246, 247, 251));
        canvas.draw_round_rect(
            vg::Rect::new(bounds.x, bounds.y, bounds.x + bounds.w, bounds.y + bounds.h),
            4.0,
            4.0,
            &bg,
        );

        if peaks.is_empty() || total == 0 {
            // empty hint
            let mut paint = vg::Paint::default();
            paint.set_color(vg::Color::from_argb(255, 140, 150, 175));
            paint.set_anti_alias(true);
            let font = crate::ui::draw_font::sans(12.0 * cx.scale_factor());
            canvas.draw_str("Load or record a clip to see its waveform", (bounds.x + 16.0 * cx.scale_factor(), bounds.y + bounds.h * 0.5 + 4.0 * cx.scale_factor()), &font, &paint);
            return;
        }

        let mid = bounds.y + bounds.h * 0.5;
        let amp = (bounds.h * 0.42).max(1.0);
        // Scale display so the loudest peak fills ~90% of the height.
        // Display only; never changes the audio.
        let peak_abs = peaks
            .iter()
            .fold(0.0f32, |m, p| m.max(p.max.abs()).max(p.min.abs()));
        let display_gain = if peak_abs > 0.000_001 { 0.9 / peak_abs } else { 1.0 };
        let draw_amp = amp * display_gain;

        // dimmed full waveform
        let mut dim = vg::Paint::default();
        dim.set_style(vg::PaintStyle::Fill);
        dim.set_color(vg::Color::from_argb(70, 75, 99, 214));
        dim.set_anti_alias(true);
        draw_peaks(canvas, &peaks, bounds.x, bounds.w, mid, draw_amp, &dim);

        // shade outside selection
        let start_x = Self::sample_to_x(bounds.x, bounds.w, trim.start.min(total), total);
        let end_x = Self::sample_to_x(bounds.x, bounds.w, trim.end.min(total), total);
        let mut shade = vg::Paint::default();
        shade.set_style(vg::PaintStyle::Fill);
        shade.set_color(vg::Color::from_argb(30, 31, 36, 51));
        if start_x > bounds.x {
            canvas.draw_rect(vg::Rect::new(bounds.x, bounds.y, start_x, bounds.y + bounds.h), &shade);
        }
        if end_x < bounds.x + bounds.w {
            canvas.draw_rect(vg::Rect::new(end_x, bounds.y, bounds.x + bounds.w, bounds.y + bounds.h), &shade);
        }

        // selected waveform (accent)
        let mut sel = vg::Paint::default();
        sel.set_style(vg::PaintStyle::Fill);
        sel.set_color(vg::Color::from_argb(220, 75, 99, 214));
        sel.set_anti_alias(true);
        canvas.save();
        canvas.clip_rect(vg::Rect::new(start_x, bounds.y, end_x, bounds.y + bounds.h), None, None);
        draw_peaks(canvas, &peaks, bounds.x, bounds.w, mid, draw_amp, &sel);
        canvas.restore();

        // trim handles
        let mut handle_paint = vg::Paint::default();
        handle_paint.set_style(vg::PaintStyle::Stroke);
        handle_paint.set_stroke_width(2.0);
        handle_paint.set_color(vg::Color::from_argb(255, 75, 99, 214));
        handle_paint.set_anti_alias(true);
        for hx in [start_x, end_x] {
            canvas.draw_line((hx, bounds.y), (hx, bounds.y + bounds.h), &handle_paint);
            let mut grip = vg::Paint::default();
            grip.set_style(vg::PaintStyle::Fill);
            grip.set_color(vg::Color::from_argb(255, 75, 99, 214));
            grip.set_anti_alias(true);
            canvas.draw_round_rect(vg::Rect::new(hx - 4.0, bounds.y + 4.0, hx + 4.0, bounds.y + 18.0), 2.0, 2.0, &grip);
            canvas.draw_round_rect(vg::Rect::new(hx - 4.0, bounds.y + bounds.h - 18.0, hx + 4.0, bounds.y + bounds.h - 4.0), 2.0, 2.0, &grip);
        }

        // playhead
        if playing || (playhead != usize::MAX && playhead > 0) {
            let ph = playhead.min(total);
            let ph_x = Self::sample_to_x(bounds.x, bounds.w, ph, total);
            let mut ph_paint = vg::Paint::default();
            ph_paint.set_style(vg::PaintStyle::Stroke);
            ph_paint.set_stroke_width(1.5);
            ph_paint.set_color(vg::Color::from_argb(230, 217, 92, 106));
            ph_paint.set_anti_alias(true);
            canvas.draw_line((ph_x, bounds.y), (ph_x, bounds.y + bounds.h), &ph_paint);
        }
    }
}

fn draw_peaks(canvas: &Canvas, peaks: &[Peak], x: f32, w: f32, mid: f32, amp: f32, paint: &vg::Paint) {
    if peaks.is_empty() {
        return;
    }
    let n = peaks.len();
    let col_w = (w / n as f32).max(1.0);
    for (i, p) in peaks.iter().enumerate() {
        let px = x + i as f32 * w / n as f32;
        let top = mid - p.max.clamp(-1.0, 1.0) * amp;
        let bot = mid - p.min.clamp(-1.0, 1.0) * amp;
        let (top, bot) = if top <= bot { (top, bot) } else { (bot, top) };
        let h = (bot - top).max(1.0);
        canvas.draw_rect(vg::Rect::new(px, top, px + col_w.ceil(), top + h), paint);
    }
}

/// Disposable tab content binds stable editor-owned state.
pub fn audio_copy_panel(cx: &mut Context) {
    VStack::new(cx, |cx| {
        // Toolbar: title + upload/record/source
        HStack::new(cx, |cx| {
            Label::new(cx, "AUDIO COPY").class("ac-title").width(Pixels(88.0));

            Button::new(cx, |cx| Label::new(cx, "Upload clip"))
                .on_press(|cx| cx.emit(AudioCopyEvent::PickFile))
                .class("ac-btn-primary");

            Binding::new(cx, AudioCopyState::is_recording, |cx, recording| {
                if recording.get(cx) {
                    Button::new(cx, |cx| Label::new(cx, "■ Stop rec"))
                        .on_press(|cx| cx.emit(AudioCopyEvent::StopRecording))
                        .class("ac-btn-record");
                } else {
                    Button::new(cx, |cx| Label::new(cx, "● Record"))
                        .on_press(|cx| cx.emit(AudioCopyEvent::StartRecording))
                        .class("ac-btn");
                }
            });

            Binding::new(cx, AudioCopyState::capture_elapsed, |cx, elapsed| {
                let elapsed = elapsed.get(cx);
                let max = AudioCopyState::capture_max_secs.get(cx);
                Label::new(cx, &format!("{elapsed:.1} s / {max:.0} s"))
                    .class("ac-info")
                    .width(Pixels(72.0));
            });

            // Recording level, driven by the 50 ms capture poll. Not a
            // `Meter`: a second vizia timer next to the header meter's makes
            // `start_timer` spin forever and freezes the editor.
            HStack::new(cx, |cx| {
                Element::new(cx)
                    .height(Stretch(1.0))
                    .width(AudioCopyState::capture_peak.map(|p| Percentage(p.clamp(0.0, 1.0) * 100.0)))
                    .background_color(Color::rgb(75, 99, 214));
            })
            .width(Pixels(72.0))
            .height(Pixels(8.0))
            .background_color(Color::rgb(225, 228, 236))
            .corner_radius(Pixels(4.0));

            Label::new(cx, "Source").class("ac-caption");
            Dropdown::new(
                cx,
                |cx| {
                    Button::new(cx, |cx| {
                        HStack::new(cx, |cx| {
                            Label::new(cx, AudioCopyState::capture_source_label)
                                .font_size(10.0)
                                .color(Color::rgb(63, 70, 88))
                                .text_wrap(false)
                                .width(Stretch(1.0))
                                .min_width(Pixels(0.0));
                            Label::new(cx, "▼").font_size(8.0).color(Color::rgb(132, 139, 154));
                        })
                        .gap(Pixels(4.0))
                        .alignment(Alignment::Center)
                        .padding_left(Pixels(8.0))
                        .padding_right(Pixels(8.0))
                        .min_width(Pixels(0.0))
                        .width(Stretch(1.0))
                        .height(Stretch(1.0))
                    })
                    .class("ac-source")
                    .width(Stretch(1.0))
                    .min_width(Pixels(0.0))
                    .on_press(|cx| {
                        cx.emit(AudioCopyEvent::LoadSources);
                        cx.emit(PopupEvent::Switch);
                    });
                },
                |cx| {
                    Binding::new(cx, AudioCopyState::capture_sources.map(|s| s.len()), |cx, _| {
                    let items = AudioCopyState::capture_sources.get(cx);
                    VStack::new(cx, |cx| {
                        for (index, source) in items.into_iter().enumerate() {
                            let label = source.label.clone();
                            Button::new(cx, move |cx| {
                                Label::new(cx, &label)
                                    .font_size(10.0)
                                    .color(Color::rgb(63, 70, 88))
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
                    });
                },
            )
            .width(Stretch(1.0))
            .min_width(Pixels(80.0));
        })
        .class("ac-toolbar");

        Binding::new(cx, AudioCopyState::capture_error, |cx, err| {
            let msg = err.get(cx);
            if !msg.is_empty() {
                Label::new(cx, &msg).class("ac-error");
            }
        });

        // Waveform card
        VStack::new(cx, |cx| {
            HStack::new(cx, |cx| {
                Label::new(
                    cx,
                    AudioCopyState::clip_info.map(|s| {
                        if s.is_empty() {
                            "No clip loaded".to_string()
                        } else {
                            s.clone()
                        }
                    }),
                )
                .class("ac-info")
                .width(Stretch(1.0))
                .min_width(Pixels(0.0));
            })
            .class("ac-wave-meta");

            HStack::new(cx, |cx| {
                Label::new(cx, "Selection").class("ac-caption");
                Label::new(cx, AudioCopyState::trim_label).class("ac-info");
                Element::new(cx).width(Stretch(1.0)).height(Pixels(0.0));
                Binding::new(cx, AudioCopyState::previewing_clip, |cx, playing_clip| {
                    let is_clip = playing_clip.get(cx);
                    Binding::new(cx, AudioCopyState::preview_position, move |cx, pos| {
                        let pos = pos.get(cx);
                        // Playhead is shown in seconds; sample rate is read from clip via label state.
                        // We display samples position as seconds using 1Hz fallback when unknown.
                        let _ = (is_clip, pos);
                        // The actual formatted playhead is emitted via status-less label below.
                        Label::new(cx, "").class("ac-info");
                    });
                });
            })
            .class("ac-wave-meta");

            WaveformView::new(cx);
        })
        .class("ac-wave-card");

        // Bottom row: playback + selection actions + engine + separate
        HStack::new(cx, |cx| {
            Binding::new(cx, AudioCopyState::preview_playing, |cx, playing| {
                let is_playing = playing.get(cx);
                Binding::new(cx, AudioCopyState::previewing_clip, move |cx, clip_playing| {
                    let clip_playing = clip_playing.get(cx);
                    let label = if is_playing && clip_playing { "Pause" } else { "Play" };
                    Button::new(cx, move |cx| Label::new(cx, label))
                        .on_press(|cx| cx.emit(AudioCopyEvent::ToggleClipPlayback))
                        .class("ac-btn-primary");
                });
            });

            Button::new(cx, |cx| Label::new(cx, "Stop"))
                .on_press(|cx| cx.emit(AudioCopyEvent::StopPlayback))
                .class("ac-btn");

            Button::new(cx, |cx| Label::new(cx, "Reset trim"))
                .on_press(|cx| cx.emit(AudioCopyEvent::ResetTrim))
                .class("ac-btn");

            Button::new(cx, |cx| Label::new(cx, "Clear"))
                .on_press(|cx| cx.emit(AudioCopyEvent::ClearClip))
                .class("ac-btn");

            Element::new(cx).width(Stretch(1.0)).height(Pixels(0.0));

            Label::new(cx, "ENGINE").class("ac-caption");
            Button::new(cx, |cx| Label::new(cx, "DSP"))
                .on_press(|cx| cx.emit(AudioCopyEvent::SetEngineMl(false)))
                .class("ac-engine")
                .toggle_class("selected", AudioCopyState::use_ml.map(|m| !*m));
            Button::new(cx, |cx| Label::new(cx, "ML"))
                .on_press(|cx| cx.emit(AudioCopyEvent::SetEngineMl(true)))
                .class("ac-engine")
                .toggle_class("selected", AudioCopyState::use_ml.map(|m| *m));

            Button::new(cx, |cx| Label::new(cx, "Separate"))
                .on_press(|cx| cx.emit(AudioCopyEvent::Separate))
                .class("ac-btn-primary");

            Binding::new(cx, AudioCopyState::jobs.map(JobOwner::is_active), |cx, busy| {
                if busy.get(cx) {
                    Button::new(cx, |cx| Label::new(cx, "Cancel"))
                        .on_press(|cx| cx.emit(AudioCopyEvent::CancelTask))
                        .class("ac-btn");
                }
            });
        })
        .class("ac-bottom");

        Label::new(cx, AudioCopyState::status).class("ac-status");

        // Stem results (shown after separation)
        Binding::new(cx, AudioCopyState::stems.map(|s| !s.is_empty()), |cx, has| {
            if has.get(cx) {
                ScrollView::new(cx, |cx| {
                    Binding::new(cx, AudioCopyState::generation.map(|g| g.0), |cx, generation| {
                        let source = ClipGeneration(generation.get(cx));
                        List::new(cx, AudioCopyState::stems, move |cx, index, item| {
                            HStack::new(cx, move |cx| {
                                Label::new(cx, item.map(|s| s.label.clone())).class("ac-stemlabel");
                                Button::new(cx, |cx| Label::new(cx, "▶"))
                                    .on_press(move |cx| cx.emit(AudioCopyEvent::Play(source, index)))
                                    .class("ac-smallbtn");
                                Button::new(cx, |cx| Label::new(cx, "Match (Local)"))
                                    .on_press(move |cx| cx.emit(AudioCopyEvent::MatchLocal(source, index)))
                                    .class("ac-smallbtn-primary");
                                Button::new(cx, |cx| Label::new(cx, "AI Match"))
                                    .on_press(move |cx| cx.emit(AudioCopyEvent::MatchAi(source, index)))
                                    .class("ac-smallbtn");
                            })
                            .class("ac-stemrow");
                        });
                    });
                })
                .class("ac-list");
            }
        });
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
            side: None,
            samples: Arc::new(vec![0.1; 2048]),
            sample_rate: 16000,
            name: name.into(),
            duration_secs: 0.128,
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
    fn clip_load_computes_peaks_and_resets_trim() {
        let mut state = state();
        let ticket = state.begin();
        let mut samples = vec![0.0f32; 1000];
        samples[0] = -0.5;
        samples[999] = 0.75;
        let clip = Clip {
            side: None,
            samples: Arc::new(samples),
            sample_rate: 1000,
            name: "t.wav".into(),
            duration_secs: 1.0,
        };
        state.on_clip_loaded(&ticket, &clip);
        assert_eq!(state.trim, TrimRange::full(1000));
        assert!(!state.peaks.is_empty());
        assert!(state.peaks.len() <= 512);
        // peaks should cover the full signal including extremes
        assert!(state.peaks.iter().any(|p| p.min <= -0.5));
        assert!(state.peaks.iter().any(|p| p.max >= 0.75));
    }

    #[test]
    fn trimmed_clip_returns_only_selected_region() {
        let mut state = state();
        state.clip = Some(Clip {
            side: None,
            samples: Arc::new((0..100).map(|i| i as f32).collect()),
            sample_rate: 100,
            name: "nums.wav".into(),
            duration_secs: 1.0,
        });
        state.trim = TrimRange { start: 10, end: 20 };
        let trimmed = state.trimmed_clip().expect("trimmed clip");
        assert_eq!(trimmed.samples.as_ref(), &(10..20).map(|i| i as f32).collect::<Vec<_>>());
        assert_eq!(trimmed.sample_rate, 100);
        assert!((trimmed.duration_secs - 0.1).abs() < 1e-6);
    }

    #[test]
    fn reset_trim_restores_full_range() {
        let mut state = state();
        state.clip = Some(clip("x.wav"));
        state.trim = TrimRange { start: 100, end: 200 };
        change(&mut state, AudioCopyEvent::ResetTrim);
        assert_eq!(state.trim, TrimRange::full(2048));
    }
}

#[cfg(test)]
mod build_tests {
    use super::*;
    use vizia_plug::vizia::{backend::BackendContext, events::EventManager};

    /// Regression: the panel used to start a second vizia timer, which hangs
    /// forever inside vizia's `modify_timer` once another timer is running.
    #[test]
    fn panel_builds_next_to_running_meter() {
        let mut backend = BackendContext::new(Context::new());
        let cx = backend.context();
        cx.windows.insert(Entity::root(), Default::default());
        AudioCopyState::new(
            Arc::new(SineParams::default()),
            PreviewPlayer::channel().0,
            Arc::new(EditorServices::default()),
        )
        .build(cx);
        crate::ui::meter::Meter::new(cx, Arc::new(crate::ui::meter::PeakMeter::new()));
        audio_copy_panel(cx);
        audio_copy_panel(cx);
        EventManager::new().flush_events(backend.context(), |_| {});
    }
}
