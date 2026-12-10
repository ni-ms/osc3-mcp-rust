//! Plugin parameters — the single source of truth for all knob values.
//!
//! `nice_plug` stores each parameter's value in atomics, so `Arc<SineParams>` is
//! shared lock-free between the GUI thread and the audio thread. The three
//! oscillators share one `OscillatorParams` definition via `#[nested]`.

use nice_plug::prelude::*;
use std::sync::Arc;
use vizia_plug::ViziaState;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FilterMode {
    #[id = "lowpass"]
    #[default]
    LowPass,
    #[id = "highpass"]
    HighPass,
    #[id = "bandpass"]
    BandPass,
    #[id = "notch"]
    Notch,
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Waveform {
    #[id = "sine"]
    #[default]
    Sine,
    #[id = "square"]
    Square,
    #[id = "triangle"]
    Triangle,
    #[id = "sawtooth"]
    Sawtooth,
}

/// One oscillator's parameters. Nested three times in [`SineParams`]; the
/// `id_prefix` on each `#[nested]` keeps host automation IDs unique
/// (`osc1_freq`, `osc2_freq`, ...).
#[derive(Params)]
pub struct OscillatorParams {
    #[id = "waveform"]
    pub waveform: EnumParam<Waveform>,
    #[id = "freq"]
    pub frequency: FloatParam,
    #[id = "detune"]
    pub detune: FloatParam,
    #[id = "phase"]
    pub phase: FloatParam,
    #[id = "gain"]
    pub gain: FloatParam,
    #[id = "octave"]
    pub octave: IntParam,
    #[id = "unison_voices"]
    pub unison_voices: IntParam,
    #[id = "unison_detune"]
    pub unison_detune: FloatParam,
    #[id = "unison_blend"]
    pub unison_blend: FloatParam,
    #[id = "unison_volume"]
    pub unison_volume: FloatParam,
    /// Stereo spread of unison voices across the field (0 = mono, 1 = full L/R).
    #[id = "unison_spread"]
    pub unison_spread: FloatParam,
}

impl OscillatorParams {
    /// Build an oscillator with per-instance defaults. All three oscillators
    /// share identical ranges, smoothing, and formatting.
    fn new(
        default_wave: Waveform,
        default_freq: f32,
        default_gain_db: f32,
        default_octave: i32,
    ) -> Self {
        Self {
            waveform: EnumParam::new("Waveform", default_wave),
            frequency: FloatParam::new(
                "Frequency",
                default_freq,
                FloatRange::Skewed {
                    min: 20.0,
                    max: 20_000.0,
                    factor: 0.5,
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(50.0))
            // `v2s_f32_hz_then_khz` already appends "Hz"/"kHz"; do NOT also set
            // `.with_unit(" Hz")` or the readout reads e.g. "1.50 kHz Hz".
            .with_value_to_string(formatters::v2s_f32_hz_then_khz(2))
            .with_string_to_value(formatters::s2v_f32_hz_then_khz()),

            detune: FloatParam::new(
                "Detune",
                0.0,
                FloatRange::Linear {
                    min: -100.0,
                    max: 100.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(50.0))
            .with_unit(" cents")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),

            phase: FloatParam::new("Phase", 0.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(50.0))
                .with_unit("")
                .with_value_to_string(Arc::new(|value| format!("{:.0}°", value * 360.0)))
                .with_string_to_value(Arc::new(|string| {
                    string
                        .trim_end_matches('°')
                        .parse()
                        .ok()
                        .map(|x: f32| x / 360.0)
                })),

            gain: FloatParam::new(
                "Gain",
                util::db_to_gain(default_gain_db),
                FloatRange::Linear {
                    min: util::db_to_gain(-36.0),
                    max: util::db_to_gain(0.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(50.0))
            .with_unit(" dB")
            .with_value_to_string(formatters::v2s_f32_gain_to_db(2))
            .with_string_to_value(formatters::s2v_f32_gain_to_db()),

            octave: IntParam::new(
                "Octave",
                default_octave,
                IntRange::Linear { min: -4, max: 4 },
            ),

            unison_voices: IntParam::new("Unison Voices", 1, IntRange::Linear { min: 1, max: 8 })
                .with_unit(" voices"),
            unison_detune: FloatParam::new(
                "Unison Detune",
                0.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: 50.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(50.0))
            .with_unit(" cents"),
            unison_blend: FloatParam::new(
                "Unison Blend",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(50.0))
            .with_value_to_string(formatters::v2s_f32_percentage(1)),
            unison_volume: FloatParam::new(
                "Unison Volume",
                1.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(50.0))
            .with_value_to_string(formatters::v2s_f32_percentage(1)),
            unison_spread: FloatParam::new(
                "Unison Spread",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(50.0))
            .with_value_to_string(formatters::v2s_f32_percentage(1)),
        }
    }
}

#[derive(Params)]
pub struct FilterParams {
    #[id = "mode"]
    pub mode: EnumParam<FilterMode>,
    #[id = "cutoff"]
    pub cutoff: FloatParam,
    #[id = "resonance"]
    pub resonance: FloatParam,
    #[id = "drive"]
    pub drive: FloatParam,
    /// Bipolar filter-envelope depth, in octaves. The per-voice filter envelope
    /// (see [`SineParams::filter_env`]) scales the cutoff by `2^(env_amount *
    /// env_level)`. `0` (the default) disables the envelope, so existing patches
    /// are unchanged.
    #[id = "env_amount"]
    pub env_amount: FloatParam,
}

impl Default for FilterParams {
    fn default() -> Self {
        Self {
            mode: EnumParam::new("Filter Mode", FilterMode::LowPass),
            cutoff: FloatParam::new(
                "Filter Cutoff",
                20000.0,
                FloatRange::Skewed {
                    min: 20.0,
                    max: 20000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(SmoothingStyle::Logarithmic(50.0))
            // Formatter emits its own "Hz"/"kHz"; no `.with_unit` (see frequency).
            .with_value_to_string(formatters::v2s_f32_hz_then_khz(0)),

            resonance: FloatParam::new(
                "Filter Resonance",
                0.0,
                FloatRange::Linear { min: 0.0, max: 1.0 },
            )
            .with_smoother(SmoothingStyle::Linear(50.0))
            .with_unit("%")
            .with_value_to_string(formatters::v2s_f32_percentage(0)),

            drive: FloatParam::new(
                "Filter Drive",
                1.0,
                FloatRange::Linear { min: 1.0, max: 5.0 },
            )
            .with_smoother(SmoothingStyle::Linear(50.0)),

            env_amount: FloatParam::new(
                "Filter Env Amount",
                0.0,
                FloatRange::Linear {
                    min: -8.0,
                    max: 8.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(50.0))
            .with_unit(" oct")
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
        }
    }
}

#[derive(Params)]
pub struct AdsrParams {
    #[id = "attack"]
    pub attack: FloatParam,
    #[id = "decay"]
    pub decay: FloatParam,
    #[id = "sustain"]
    pub sustain: FloatParam,
    #[id = "release"]
    pub release: FloatParam,
}

impl Default for AdsrParams {
    fn default() -> Self {
        Self {
            attack: FloatParam::new(
                "Attack",
                0.01,
                FloatRange::Skewed {
                    min: 0.001,
                    max: 5.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_unit(" s")
            .with_value_to_string(formatters::v2s_f32_rounded(3)),

            decay: FloatParam::new(
                "Decay",
                0.5,
                FloatRange::Skewed {
                    min: 0.001,
                    max: 5.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_unit(" s"),

            sustain: FloatParam::new("Sustain", 0.7, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(10.0))
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(1)),

            release: FloatParam::new(
                "Release",
                1.0,
                FloatRange::Skewed {
                    min: 0.001,
                    max: 10.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(SmoothingStyle::Linear(10.0))
            .with_unit(" s"),
        }
    }
}

#[derive(Params)]
pub struct EffectsParams {
    #[id = "fx_dist_on"]
    pub dist_on: BoolParam,
    #[id = "fx_dist_drive"]
    pub dist_drive: FloatParam,
    #[id = "fx_dist_mix"]
    pub dist_mix: FloatParam,

    #[id = "fx_fl_on"]
    pub flanger_on: BoolParam,
    #[id = "fx_fl_rate"]
    pub flanger_rate: FloatParam,
    #[id = "fx_fl_depth"]
    pub flanger_depth: FloatParam,
    #[id = "fx_fl_fb"]
    pub flanger_feedback: FloatParam,
    #[id = "fx_fl_mix"]
    pub flanger_mix: FloatParam,

    #[id = "fx_ch_on"]
    pub chorus_on: BoolParam,
    #[id = "fx_ch_rate"]
    pub chorus_rate: FloatParam,
    #[id = "fx_ch_depth"]
    pub chorus_depth: FloatParam,
    #[id = "fx_ch_mix"]
    pub chorus_mix: FloatParam,

    #[id = "fx_dly_on"]
    pub delay_on: BoolParam,
    #[id = "fx_dly_time"]
    pub delay_time: FloatParam,
    #[id = "fx_dly_fb"]
    pub delay_feedback: FloatParam,
    #[id = "fx_dly_mix"]
    pub delay_mix: FloatParam,
    #[id = "fx_dly_pingpong"]
    pub delay_pingpong: BoolParam,

    #[id = "fx_rev_on"]
    pub reverb_on: BoolParam,
    #[id = "fx_rev_size"]
    pub reverb_size: FloatParam,
    #[id = "fx_rev_damp"]
    pub reverb_damp: FloatParam,
    #[id = "fx_rev_mix"]
    pub reverb_mix: FloatParam,
}

/// A normalized 0–1 effect control (mix, depth, drive, size, damping).
fn fx_amount(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max: 1.0 })
        .with_smoother(SmoothingStyle::Linear(50.0))
        .with_value_to_string(formatters::v2s_f32_percentage(0))
}

/// A feedback control clamped below unity so the delay line stays stable.
fn fx_feedback(name: &'static str, default: f32, max: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0.0, max })
        .with_smoother(SmoothingStyle::Linear(50.0))
        .with_value_to_string(formatters::v2s_f32_percentage(0))
}

/// An LFO rate in Hz.
fn fx_rate(name: &'static str, default: f32) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed {
            min: 0.05,
            max: 5.0,
            factor: FloatRange::skew_factor(-1.0),
        },
    )
    .with_smoother(SmoothingStyle::Linear(50.0))
    .with_unit(" Hz")
    .with_value_to_string(formatters::v2s_f32_rounded(2))
}

/// The delay time in milliseconds, matching `MAX_DELAY_MS` in the DSP.
fn fx_delay_time() -> FloatParam {
    FloatParam::new(
        "Delay Time",
        350.0,
        FloatRange::Skewed {
            min: 1.0,
            max: 2000.0,
            factor: FloatRange::skew_factor(-1.0),
        },
    )
    .with_smoother(SmoothingStyle::Linear(50.0))
    .with_unit(" ms")
    .with_value_to_string(formatters::v2s_f32_rounded(1))
}

impl Default for EffectsParams {
    fn default() -> Self {
        Self {
            // Every effect starts bypassed so existing patches and audio are
            // bit-identical with the dry synth.
            dist_on: BoolParam::new("Distortion On", false),
            dist_drive: fx_amount("Distortion Drive", 0.3),
            dist_mix: fx_amount("Distortion Mix", 1.0),

            flanger_on: BoolParam::new("Flanger On", false),
            flanger_rate: fx_rate("Flanger Rate", 0.5),
            flanger_depth: fx_amount("Flanger Depth", 0.5),
            flanger_feedback: fx_feedback("Flanger Feedback", 0.5, 0.9),
            flanger_mix: fx_amount("Flanger Mix", 0.5),

            chorus_on: BoolParam::new("Chorus On", false),
            chorus_rate: fx_rate("Chorus Rate", 0.8),
            chorus_depth: fx_amount("Chorus Depth", 0.5),
            chorus_mix: fx_amount("Chorus Mix", 0.5),

            delay_on: BoolParam::new("Delay On", false),
            delay_time: fx_delay_time(),
            delay_feedback: fx_feedback("Delay Feedback", 0.35, 0.95),
            delay_mix: fx_amount("Delay Mix", 0.3),
            delay_pingpong: BoolParam::new("Delay Ping-Pong", false),

            reverb_on: BoolParam::new("Reverb On", false),
            reverb_size: fx_amount("Reverb Size", 0.5),
            reverb_damp: fx_amount("Reverb Damping", 0.5),
            reverb_mix: fx_amount("Reverb Mix", 0.3),
        }
    }
}

#[derive(Params)]
pub struct SineParams {
    #[persist = "editor-state"]
    pub editor_state: Arc<ViziaState>,

    #[nested(id_prefix = "osc1", group = "Oscillator 1")]
    pub osc1: OscillatorParams,
    #[nested(id_prefix = "osc2", group = "Oscillator 2")]
    pub osc2: OscillatorParams,
    #[nested(id_prefix = "osc3", group = "Oscillator 3")]
    pub osc3: OscillatorParams,

    #[nested(id_prefix = "filter", group = "Filter")]
    pub filter: FilterParams,

    #[nested(group = "Envelope")]
    pub adsr: AdsrParams,

    /// Dedicated ADSR that modulates the filter cutoff. Shares the `AdsrParams`
    /// shape as the amp envelope but with its own (`fenv_`-prefixed) param IDs.
    /// Its depth/direction is set by [`FilterParams::env_amount`].
    #[nested(id_prefix = "fenv", group = "Filter Envelope")]
    pub filter_env: AdsrParams,

    /// Master effects applied after the voice mix. All effects default to off.
    #[nested(group = "Effects")]
    pub effects: EffectsParams,
}

impl Default for SineParams {
    fn default() -> Self {
        Self {
            editor_state: crate::ui::editor::default_state(),

            osc1: OscillatorParams::new(Waveform::Sine, 440.0, -6.0, 0),
            osc2: OscillatorParams::new(Waveform::Sawtooth, 880.0, -12.0, -1),
            osc3: OscillatorParams::new(Waveform::Square, 220.0, -18.0, 1),

            filter: FilterParams::default(),
            adsr: AdsrParams::default(),
            filter_env: AdsrParams::default(),
            effects: EffectsParams::default(),
        }
    }
}
