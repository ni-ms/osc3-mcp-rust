use nice_plug::midi::{Key, MidiConfig, NoteEvent};
use nice_plug::prelude::*;

use std::num::NonZeroU32;
use std::sync::Arc;

mod ai;
mod audio_copy;
mod dsp;
mod jobs;
mod parameter_access;
mod params;
mod ui;

pub use params::{AdsrParams, FilterMode, FilterParams, OscillatorParams, SineParams, Waveform};
pub use ui::PeakMeter;

use audio_copy::PreviewPlayer;
use audio_copy::playback::PreviewPlayback;
use dsp::{EffectsChain, FrameParams, FxFrame, StereoSample, Voice};

/// Number of polyphonic voices in the pool.
const NUM_VOICES: usize = 16;

/// Per-block decay applied to the published output peak so the meter falls back
/// smoothly between transients (~0.85 ≈ a natural VU-style release at audio
/// block rates).
const METER_DECAY: f32 = 0.85;

use std::sync::atomic::{AtomicU32, Ordering};

pub struct SineSynth {
    editor_sample_rate: Arc<AtomicU32>,
    params: Arc<SineParams>,
    sample_rate: f32,
    voices: Vec<Voice>,
    /// Output level published to the GUI meter. Lock-free; written once per block.
    peak_meter: Arc<PeakMeter>,
    /// Control-side preview producer shared with the Audio Copy tab.
    preview: Arc<PreviewPlayer>,
    /// Playback and cursor are exclusively owned by the audio callback.
    preview_playback: PreviewPlayback,
    /// Master effects applied to the summed voice signal before the limiter.
    effects: EffectsChain,
    audition_note: Arc<ui::keyboard::AuditionNote>,
    /// Debug builds: hold middle C when TONEMORPH_TEST_TONE is set, to check
    /// the audio path without touching the GUI.
    #[cfg(debug_assertions)]
    debug_test_tone: bool,
    audition_voice: Voice,
    audition_active_note: u8,
}

impl Default for SineSynth {
    fn default() -> Self {
        let sample_rate = 44100.0;
        let mut voices = Vec::with_capacity(NUM_VOICES);
        for i in 0..NUM_VOICES {
            let pan = if NUM_VOICES <= 1 {
                0.0
            } else {
                (i as f32 / (NUM_VOICES - 1) as f32) * 0.7 - 0.35
            };
            voices.push(Voice::new_with_pan(sample_rate, pan));
        }

        let (preview, preview_playback) = PreviewPlayer::channel();
        Self {
            params: Arc::new(SineParams::default()),
            sample_rate,
            editor_sample_rate: Arc::new(AtomicU32::new(sample_rate.to_bits())),
            voices,
            peak_meter: Arc::new(PeakMeter::new()),
            preview,
            preview_playback,
            effects: EffectsChain::new(sample_rate),
            audition_note: Arc::new(ui::keyboard::AuditionNote::new()),
            #[cfg(debug_assertions)]
            debug_test_tone: std::env::var_os("TONEMORPH_TEST_TONE").is_some(),
            audition_voice: Voice::new_with_pan(sample_rate, 0.0),
            audition_active_note: ui::keyboard::NOTE_OFF,
        }
    }
}

impl SineSynth {
    /// Pushes the current unison voice counts to every voice. Control-rate, so
    /// this runs once per process block rather than per sample.
    fn sync_unison_voice_counts(&mut self) {
        let counts = [
            self.params.osc1.unison_voices.value() as usize,
            self.params.osc2.unison_voices.value() as usize,
            self.params.osc3.unison_voices.value() as usize,
        ];
        self.audition_voice.set_unison_voices(counts);
        for voice in &mut self.voices {
            voice.set_unison_voices(counts);
        }
    }

    fn handle_note_event(&mut self, event: NoteEvent<()>) {
        match event {
            NoteEvent::NoteOn {
                key: Key::Number(note),
                velocity,
                ..
            } => {
                if velocity > 0.0 {
                    if let Some(voice) = self.voices.iter_mut().find(|v| v.is_free()) {
                        voice.note_on(note, velocity);
                    } else if let Some((oldest_idx, _)) =
                        self.voices.iter().enumerate().max_by_key(|(_, v)| v.age())
                    {
                        self.voices[oldest_idx].note_on(note, velocity);
                    }
                }
            }
            NoteEvent::NoteOff {
                key: Key::Number(note),
                ..
            } => {
                for voice in &mut self.voices {
                    voice.release_if_matches(note);
                }
            }
            NoteEvent::NoteOff {
                key: Key::Wildcard, ..
            }
            | NoteEvent::Choke { .. } => {
                for voice in &mut self.voices {
                    voice.note_off();
                }
            }
            _ => {}
        }
    }
}

/// Transparent soft limiter: linear below -1 dBFS, smooth tanh knee above.
#[inline]
fn soft_limit(x: f32) -> f32 {
    const THRESH: f32 = 0.891_250_94; // -1 dBFS
    let a = x.abs();
    if a <= THRESH {
        x
    } else {
        let sign = if x.is_sign_negative() { -1.0 } else { 1.0 };
        let over = (a - THRESH) / (1.0 - THRESH);
        sign * (THRESH + (1.0 - THRESH) * over.tanh())
    }
}

impl Plugin for SineSynth {
    const NAME: &'static str = "Triple Oscillator Synth";
    const VENDOR: &'static str = "Your Name";
    const URL: &'static str = "www.your.website";
    const EMAIL: &'static str = "your@email.com";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[AudioIOLayout {
        main_input_channels: None,
        main_output_channels: NonZeroU32::new(2),
        ..AudioIOLayout::const_default()
    }];

    const MIDI_INPUT: MidiConfig = MidiConfig::Basic;

    type SysExMessage = ();
    type BackgroundTask = ();
    type Editor = vizia_plug::ViziaEditor;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        ui::editor::create(
            self.params.clone(),
            self.peak_meter.clone(),
            self.editor_sample_rate.clone(),
            self.preview.clone(),
            self.audition_note.clone(),
        )
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = buffer_config.sample_rate;
        self.editor_sample_rate
            .store(self.sample_rate.to_bits(), Ordering::Relaxed);
        self.audition_voice.set_sample_rate(self.sample_rate);
        for voice in &mut self.voices {
            voice.set_sample_rate(self.sample_rate);
        }
        self.effects.set_sample_rate(self.sample_rate);
        true
    }

    fn reset(&mut self) {
        self.audition_note.set(ui::keyboard::NOTE_OFF);
        self.audition_active_note = ui::keyboard::NOTE_OFF;
        self.audition_voice.reset();
        for voice in &mut self.voices {
            voice.reset();
        }
        self.effects.reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let mut next_event = context.next_event();
        self.sync_unison_voice_counts();
        let mut note = self.audition_note.load();
        #[cfg(debug_assertions)]
        if self.debug_test_tone && note == ui::keyboard::NOTE_OFF {
            note = 60;
        }
        if note != self.audition_active_note {
            if note == ui::keyboard::NOTE_OFF {
                self.audition_voice.note_off();
            } else {
                self.audition_voice.note_on(note, 0.75);
            }
            self.audition_active_note = note;
        }

        let mut block_peak = 0.0f32;

        for (sample_idx, channel_samples) in buffer.iter_samples().enumerate() {
            while let Some(event) = next_event {
                if event.timing() > sample_idx as u32 {
                    break;
                }
                self.handle_note_event(event);
                next_event = context.next_event();
            }

            // Advance every smoother exactly once for this sample, then share
            // the snapshot across all voices.
            let frame = FrameParams::next(&self.params);

            let mut sample = StereoSample::ZERO;
            for voice in self.voices.iter_mut().filter(|v| v.is_active()) {
                sample.add_assign(voice.render(&frame, self.sample_rate));
            }

            if self.audition_voice.is_active() {
                sample.add_assign(self.audition_voice.render(&frame, self.sample_rate));
            }
            // Effects run on the summed stereo signal before the output limiter.
            // `FxFrame::next` advances every effects smoother exactly once.
            let fx_frame = FxFrame::next(&self.params.effects);
            let mut out = self.effects.process(sample, &fx_frame);
            out.left = soft_limit(out.left);
            out.right = soft_limit(out.right);
            block_peak = block_peak.max(out.left.abs().max(out.right.abs()));

            let mut channels = channel_samples.into_iter();
            if let Some(left) = channels.next() {
                *left = out.left;
            }
            if let Some(right) = channels.next() {
                *right = out.right;
            }
        }

        // Consume bounded preview commands and mix without allocating or
        // destroying replaced sample buffers on the callback.
        self.preview_playback.mix_into(buffer, self.sample_rate);

        // Include preview playback in the published peak (preview is mixed in
        // after the synth render above). Scan the final buffer so the meter
        // reflects what is actually heard. No allocations.
        let mut output_peak = block_peak;
        for channel_samples in buffer.iter_samples() {
            for sample in channel_samples {
                let a = sample.abs();
                if a > output_peak {
                    output_peak = a;
                }
            }
        }

        // Publish the block peak to the GUI meter, decaying the previous value
        // so the bar releases smoothly. One relaxed load + store — RT-safe.
        let released = self.peak_meter.load() * METER_DECAY;
        self.peak_meter.store(output_peak.max(released));

        ProcessStatus::Normal
    }
}

impl Vst3Plugin for SineSynth {
    const VST3_CLASS_ID: [u8; 16] = *b"TriOscSynth2025!";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Synth];
}

impl ClapPlugin for SineSynth {
    const CLAP_ID: &'static str = "com.yourdomain.triple-osc-synth";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Triple oscillator wave synthesizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::Instrument];
}

nice_export_clap!(SineSynth);
nice_export_vst3!(SineSynth);

#[cfg(test)]
mod tests;

#[cfg(test)]
extern crate self as osc3_mcp_rust;
