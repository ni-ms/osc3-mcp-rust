//! Canonical control-side parameter access. Host definitions in `params` stay
//! authoritative; neither the catalogue nor JSON lookup is used by the DSP.
//! Saved-format and AI adapters use the same typed values and host gestures.

use crate::params::EffectsParams;
use crate::{AdsrParams, FilterMode, OscillatorParams, SineParams, Waveform};
use nice_plug::prelude::{BoolParam, Enum, EnumParam, FloatParam, IntParam, Param, ParamPtr};
use serde_json::{Value, json};
use vizia_plug::widgets::RawParamEvent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OscillatorId {
    One,
    Two,
    Three,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OscillatorField {
    Waveform,
    Frequency,
    Detune,
    Phase,
    Gain,
    Octave,
    UnisonVoices,
    UnisonDetune,
    UnisonBlend,
    UnisonVolume,
    UnisonSpread,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FilterField {
    Mode,
    Cutoff,
    Resonance,
    Drive,
    EnvAmount,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvelopeId {
    Amp,
    Filter,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvelopeField {
    Attack,
    Decay,
    Sustain,
    Release,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EffectsField {
    DistortionOn,
    DistortionDrive,
    DistortionMix,
    FlangerOn,
    FlangerRate,
    FlangerDepth,
    FlangerFeedback,
    FlangerMix,
    ChorusOn,
    ChorusRate,
    ChorusDepth,
    ChorusMix,
    DelayOn,
    DelayTime,
    DelayFeedback,
    DelayMix,
    DelayPingPong,
    ReverbOn,
    ReverbSize,
    ReverbDamp,
    ReverbMix,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Oscillator(OscillatorId, OscillatorField),
    Filter(FilterField),
    Envelope(EnvelopeId, EnvelopeField),
    Effects(EffectsField),
}

/// One definition owns control names, semantic units and host routing. The
/// original host attributes, ranges/defaults/smoothing remain in `params.rs`.
#[derive(Debug)]
pub struct ParameterDescriptor {
    pub id: ParameterId,
    pub name: &'static str,
    // Retained as the independent host-ID compatibility/diagnostic contract.
    #[allow(dead_code)]
    pub host_id: &'static str,
    pub unit: &'static str,
    pub description: &'static str,
    target: Target,
}

macro_rules! catalogue {
    ($($id:ident, $name:literal, $host:literal, $unit:literal, $description:literal, $target:expr;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[repr(usize)]
        pub enum ParameterId { $($id,)* }
        impl ParameterId {
            pub const ALL: [Self; 67] = [$(Self::$id,)*];
            pub fn descriptor(self) -> &'static ParameterDescriptor { &CATALOG[self as usize] }
            pub fn read_effective(self, params: &SineParams) -> ParameterValue {
                self.descriptor().host_parameter(params).read_effective()
            }
            pub fn from_name(name: &str) -> Option<Self> {
                let name = name.trim();
                Self::ALL.into_iter().find(|id| id.descriptor().name == name)
            }
        }
        pub const CATALOG: [ParameterDescriptor; 67] = [$(ParameterDescriptor {
            id: ParameterId::$id, name: $name, host_id: $host, unit: $unit,
            description: $description, target: $target,
        },)*];
    };
}

catalogue! {
    Waveform1, "waveform1", "osc1_waveform", "waveform", "Oscillator 1: Waveform", Target::Oscillator(OscillatorId::One, OscillatorField::Waveform);
    Frequency1, "frequency1", "osc1_freq", "Hz", "Oscillator 1: Reference tuning; rendered relative to 440 Hz", Target::Oscillator(OscillatorId::One, OscillatorField::Frequency);
    Detune1, "detune1", "osc1_detune", "cents", "Oscillator 1: Pitch detune", Target::Oscillator(OscillatorId::One, OscillatorField::Detune);
    Phase1, "phase1", "osc1_phase", "turns", "Oscillator 1: Oscillator phase", Target::Oscillator(OscillatorId::One, OscillatorField::Phase);
    Gain1, "gain1", "osc1_gain", "linear gain", "Oscillator 1: Oscillator gain", Target::Oscillator(OscillatorId::One, OscillatorField::Gain);
    Octave1, "octave1", "osc1_octave", "octaves", "Oscillator 1: Octave offset", Target::Oscillator(OscillatorId::One, OscillatorField::Octave);
    UnisonVoices1, "unison_voices1", "osc1_unison_voices", "voices", "Oscillator 1: Unison voice count", Target::Oscillator(OscillatorId::One, OscillatorField::UnisonVoices);
    UnisonDetune1, "unison_detune1", "osc1_unison_detune", "cents", "Oscillator 1: Unison detune", Target::Oscillator(OscillatorId::One, OscillatorField::UnisonDetune);
    UnisonBlend1, "unison_blend1", "osc1_unison_blend", "ratio", "Oscillator 1: Unison blend", Target::Oscillator(OscillatorId::One, OscillatorField::UnisonBlend);
    UnisonVolume1, "unison_volume1", "osc1_unison_volume", "linear gain", "Oscillator 1: Unison gain", Target::Oscillator(OscillatorId::One, OscillatorField::UnisonVolume);
    UnisonSpread1, "unison_spread1", "osc1_unison_spread", "ratio", "Oscillator 1: Unison stereo spread", Target::Oscillator(OscillatorId::One, OscillatorField::UnisonSpread);
    Waveform2, "waveform2", "osc2_waveform", "waveform", "Oscillator 2: Waveform", Target::Oscillator(OscillatorId::Two, OscillatorField::Waveform);
    Frequency2, "frequency2", "osc2_freq", "Hz", "Oscillator 2: Reference tuning; rendered relative to 440 Hz", Target::Oscillator(OscillatorId::Two, OscillatorField::Frequency);
    Detune2, "detune2", "osc2_detune", "cents", "Oscillator 2: Pitch detune", Target::Oscillator(OscillatorId::Two, OscillatorField::Detune);
    Phase2, "phase2", "osc2_phase", "turns", "Oscillator 2: Oscillator phase", Target::Oscillator(OscillatorId::Two, OscillatorField::Phase);
    Gain2, "gain2", "osc2_gain", "linear gain", "Oscillator 2: Oscillator gain", Target::Oscillator(OscillatorId::Two, OscillatorField::Gain);
    Octave2, "octave2", "osc2_octave", "octaves", "Oscillator 2: Octave offset", Target::Oscillator(OscillatorId::Two, OscillatorField::Octave);
    UnisonVoices2, "unison_voices2", "osc2_unison_voices", "voices", "Oscillator 2: Unison voice count", Target::Oscillator(OscillatorId::Two, OscillatorField::UnisonVoices);
    UnisonDetune2, "unison_detune2", "osc2_unison_detune", "cents", "Oscillator 2: Unison detune", Target::Oscillator(OscillatorId::Two, OscillatorField::UnisonDetune);
    UnisonBlend2, "unison_blend2", "osc2_unison_blend", "ratio", "Oscillator 2: Unison blend", Target::Oscillator(OscillatorId::Two, OscillatorField::UnisonBlend);
    UnisonVolume2, "unison_volume2", "osc2_unison_volume", "linear gain", "Oscillator 2: Unison gain", Target::Oscillator(OscillatorId::Two, OscillatorField::UnisonVolume);
    UnisonSpread2, "unison_spread2", "osc2_unison_spread", "ratio", "Oscillator 2: Unison stereo spread", Target::Oscillator(OscillatorId::Two, OscillatorField::UnisonSpread);
    Waveform3, "waveform3", "osc3_waveform", "waveform", "Oscillator 3: Waveform", Target::Oscillator(OscillatorId::Three, OscillatorField::Waveform);
    Frequency3, "frequency3", "osc3_freq", "Hz", "Oscillator 3: Reference tuning; rendered relative to 440 Hz", Target::Oscillator(OscillatorId::Three, OscillatorField::Frequency);
    Detune3, "detune3", "osc3_detune", "cents", "Oscillator 3: Pitch detune", Target::Oscillator(OscillatorId::Three, OscillatorField::Detune);
    Phase3, "phase3", "osc3_phase", "turns", "Oscillator 3: Oscillator phase", Target::Oscillator(OscillatorId::Three, OscillatorField::Phase);
    Gain3, "gain3", "osc3_gain", "linear gain", "Oscillator 3: Oscillator gain", Target::Oscillator(OscillatorId::Three, OscillatorField::Gain);
    Octave3, "octave3", "osc3_octave", "octaves", "Oscillator 3: Octave offset", Target::Oscillator(OscillatorId::Three, OscillatorField::Octave);
    UnisonVoices3, "unison_voices3", "osc3_unison_voices", "voices", "Oscillator 3: Unison voice count", Target::Oscillator(OscillatorId::Three, OscillatorField::UnisonVoices);
    UnisonDetune3, "unison_detune3", "osc3_unison_detune", "cents", "Oscillator 3: Unison detune", Target::Oscillator(OscillatorId::Three, OscillatorField::UnisonDetune);
    UnisonBlend3, "unison_blend3", "osc3_unison_blend", "ratio", "Oscillator 3: Unison blend", Target::Oscillator(OscillatorId::Three, OscillatorField::UnisonBlend);
    UnisonVolume3, "unison_volume3", "osc3_unison_volume", "linear gain", "Oscillator 3: Unison gain", Target::Oscillator(OscillatorId::Three, OscillatorField::UnisonVolume);
    UnisonSpread3, "unison_spread3", "osc3_unison_spread", "ratio", "Oscillator 3: Unison stereo spread", Target::Oscillator(OscillatorId::Three, OscillatorField::UnisonSpread);
    FilterMode, "filter_mode", "filter_mode", "mode", "Filter mode", Target::Filter(FilterField::Mode);
    FilterCutoff, "filter_cutoff", "filter_cutoff", "Hz", "Filter cutoff", Target::Filter(FilterField::Cutoff);
    FilterResonance, "filter_resonance", "filter_resonance", "ratio", "Filter resonance", Target::Filter(FilterField::Resonance);
    FilterDrive, "filter_drive", "filter_drive", "linear gain", "Filter drive", Target::Filter(FilterField::Drive);
    FilterEnvAmount, "filter_env_amount", "filter_env_amount", "octaves", "Filter envelope depth; zero disables the sweep", Target::Filter(FilterField::EnvAmount);
    Attack, "attack", "attack", "seconds", "Amp envelope attack", Target::Envelope(EnvelopeId::Amp, EnvelopeField::Attack);
    Decay, "decay", "decay", "seconds", "Amp envelope decay", Target::Envelope(EnvelopeId::Amp, EnvelopeField::Decay);
    Sustain, "sustain", "sustain", "ratio", "Amp envelope sustain", Target::Envelope(EnvelopeId::Amp, EnvelopeField::Sustain);
    Release, "release", "release", "seconds", "Amp envelope release", Target::Envelope(EnvelopeId::Amp, EnvelopeField::Release);
    FilterAttack, "filter_attack", "fenv_attack", "seconds", "Filter envelope attack", Target::Envelope(EnvelopeId::Filter, EnvelopeField::Attack);
    FilterDecay, "filter_decay", "fenv_decay", "seconds", "Filter envelope decay", Target::Envelope(EnvelopeId::Filter, EnvelopeField::Decay);
    FilterSustain, "filter_sustain", "fenv_sustain", "ratio", "Filter envelope sustain", Target::Envelope(EnvelopeId::Filter, EnvelopeField::Sustain);
    FilterRelease, "filter_release", "fenv_release", "seconds", "Filter envelope release", Target::Envelope(EnvelopeId::Filter, EnvelopeField::Release);
    FxDistOn, "fx_dist_on", "fx_dist_on", "switch", "Distortion: enable the drive stage", Target::Effects(EffectsField::DistortionOn);
    FxDistDrive, "fx_dist_drive", "fx_dist_drive", "ratio", "Distortion: drive amount", Target::Effects(EffectsField::DistortionDrive);
    FxDistMix, "fx_dist_mix", "fx_dist_mix", "ratio", "Distortion: dry/wet mix", Target::Effects(EffectsField::DistortionMix);
    FxFlOn, "fx_fl_on", "fx_fl_on", "switch", "Flanger: enable", Target::Effects(EffectsField::FlangerOn);
    FxFlRate, "fx_fl_rate", "fx_fl_rate", "Hz", "Flanger: LFO rate", Target::Effects(EffectsField::FlangerRate);
    FxFlDepth, "fx_fl_depth", "fx_fl_depth", "ratio", "Flanger: modulation depth", Target::Effects(EffectsField::FlangerDepth);
    FxFlFb, "fx_fl_fb", "fx_fl_fb", "ratio", "Flanger: feedback", Target::Effects(EffectsField::FlangerFeedback);
    FxFlMix, "fx_fl_mix", "fx_fl_mix", "ratio", "Flanger: dry/wet mix", Target::Effects(EffectsField::FlangerMix);
    FxChOn, "fx_ch_on", "fx_ch_on", "switch", "Chorus: enable", Target::Effects(EffectsField::ChorusOn);
    FxChRate, "fx_ch_rate", "fx_ch_rate", "Hz", "Chorus: LFO rate", Target::Effects(EffectsField::ChorusRate);
    FxChDepth, "fx_ch_depth", "fx_ch_depth", "ratio", "Chorus: modulation depth", Target::Effects(EffectsField::ChorusDepth);
    FxChMix, "fx_ch_mix", "fx_ch_mix", "ratio", "Chorus: dry/wet mix", Target::Effects(EffectsField::ChorusMix);
    FxDlyOn, "fx_dly_on", "fx_dly_on", "switch", "Delay: enable", Target::Effects(EffectsField::DelayOn);
    FxDlyTime, "fx_dly_time", "fx_dly_time", "ms", "Delay: delay time in milliseconds", Target::Effects(EffectsField::DelayTime);
    FxDlyFb, "fx_dly_fb", "fx_dly_fb", "ratio", "Delay: feedback", Target::Effects(EffectsField::DelayFeedback);
    FxDlyMix, "fx_dly_mix", "fx_dly_mix", "ratio", "Delay: dry/wet mix", Target::Effects(EffectsField::DelayMix);
    FxDlyPingpong, "fx_dly_pingpong", "fx_dly_pingpong", "switch", "Delay: ping-pong stereo routing", Target::Effects(EffectsField::DelayPingPong);
    FxRevOn, "fx_rev_on", "fx_rev_on", "switch", "Reverb: enable", Target::Effects(EffectsField::ReverbOn);
    FxRevSize, "fx_rev_size", "fx_rev_size", "ratio", "Reverb: room size", Target::Effects(EffectsField::ReverbSize);
    FxRevDamp, "fx_rev_damp", "fx_rev_damp", "ratio", "Reverb: high-frequency damping", Target::Effects(EffectsField::ReverbDamp);
    FxRevMix, "fx_rev_mix", "fx_rev_mix", "ratio", "Reverb: dry/wet mix", Target::Effects(EffectsField::ReverbMix);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParameterValue {
    Float(f32),
    Int(i32),
    Bool(bool),
    Waveform(Waveform),
    FilterMode(FilterMode),
}
impl ParameterValue {
    pub fn to_json(self) -> Value {
        match self {
            Self::Float(value) => json!(value),
            Self::Int(value) => json!(value),
            Self::Bool(value) => json!(value),
            Self::Waveform(value) => json!(wave_to_id(value)),
            Self::FilterMode(value) => json!(mode_to_id(value)),
        }
    }

    pub fn display(self) -> String {
        match self {
            Self::Float(value) => format!("{:.4}", value)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_string(),
            Self::Int(value) => value.to_string(),
            Self::Bool(value) => if value { "on" } else { "off" }.to_string(),
            Self::Waveform(value) => wave_to_id(value).to_string(),
            Self::FilterMode(value) => mode_to_id(value).to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterKind {
    Float,
    Integer,
    Bool,
    Waveform,
    FilterMode,
}

pub struct ParameterMetadata {
    pub kind: ParameterKind,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub default: Value,
    pub choices: &'static [&'static str],
    pub aliases: &'static [(&'static str, &'static str)],
}

/// A borrowed host parameter, resolved only while its owner is borrowed.
/// No raw pointer or borrowed parameter is retained by queued commands.
#[derive(Clone, Copy)]
pub enum HostParameter<'a> {
    Float(&'a FloatParam),
    Int(&'a IntParam),
    Bool(&'a BoolParam),
    Waveform(&'a EnumParam<Waveform>),
    FilterMode(&'a EnumParam<FilterMode>),
}

impl ParameterDescriptor {
    pub fn host_parameter<'a>(&self, params: &'a SineParams) -> HostParameter<'a> {
        match self.target {
            Target::Oscillator(osc, field) => {
                let group = match osc {
                    OscillatorId::One => &params.osc1,
                    OscillatorId::Two => &params.osc2,
                    OscillatorId::Three => &params.osc3,
                };
                oscillator_parameter(group, field)
            }
            Target::Envelope(envelope, field) => {
                let group = match envelope {
                    EnvelopeId::Amp => &params.adsr,
                    EnvelopeId::Filter => &params.filter_env,
                };
                envelope_parameter(group, field)
            }
            Target::Filter(field) => match field {
                FilterField::Mode => HostParameter::FilterMode(&params.filter.mode),
                FilterField::Cutoff => HostParameter::Float(&params.filter.cutoff),
                FilterField::Resonance => HostParameter::Float(&params.filter.resonance),
                FilterField::Drive => HostParameter::Float(&params.filter.drive),
                FilterField::EnvAmount => HostParameter::Float(&params.filter.env_amount),
            },
            Target::Effects(field) => effects_parameter(&params.effects, field),
        }
    }
    pub fn metadata(&self, params: &SineParams) -> ParameterMetadata {
        self.host_parameter(params).metadata()
    }
}

fn oscillator_parameter(group: &OscillatorParams, field: OscillatorField) -> HostParameter<'_> {
    match field {
        OscillatorField::Waveform => HostParameter::Waveform(&group.waveform),
        OscillatorField::Frequency => HostParameter::Float(&group.frequency),
        OscillatorField::Detune => HostParameter::Float(&group.detune),
        OscillatorField::Phase => HostParameter::Float(&group.phase),
        OscillatorField::Gain => HostParameter::Float(&group.gain),
        OscillatorField::Octave => HostParameter::Int(&group.octave),
        OscillatorField::UnisonVoices => HostParameter::Int(&group.unison_voices),
        OscillatorField::UnisonDetune => HostParameter::Float(&group.unison_detune),
        OscillatorField::UnisonBlend => HostParameter::Float(&group.unison_blend),
        OscillatorField::UnisonVolume => HostParameter::Float(&group.unison_volume),
        OscillatorField::UnisonSpread => HostParameter::Float(&group.unison_spread),
    }
}
fn envelope_parameter(group: &AdsrParams, field: EnvelopeField) -> HostParameter<'_> {
    match field {
        EnvelopeField::Attack => HostParameter::Float(&group.attack),
        EnvelopeField::Decay => HostParameter::Float(&group.decay),
        EnvelopeField::Sustain => HostParameter::Float(&group.sustain),
        EnvelopeField::Release => HostParameter::Float(&group.release),
    }
}
fn effects_parameter(group: &EffectsParams, field: EffectsField) -> HostParameter<'_> {
    match field {
        EffectsField::DistortionOn => HostParameter::Bool(&group.dist_on),
        EffectsField::DistortionDrive => HostParameter::Float(&group.dist_drive),
        EffectsField::DistortionMix => HostParameter::Float(&group.dist_mix),
        EffectsField::FlangerOn => HostParameter::Bool(&group.flanger_on),
        EffectsField::FlangerRate => HostParameter::Float(&group.flanger_rate),
        EffectsField::FlangerDepth => HostParameter::Float(&group.flanger_depth),
        EffectsField::FlangerFeedback => HostParameter::Float(&group.flanger_feedback),
        EffectsField::FlangerMix => HostParameter::Float(&group.flanger_mix),
        EffectsField::ChorusOn => HostParameter::Bool(&group.chorus_on),
        EffectsField::ChorusRate => HostParameter::Float(&group.chorus_rate),
        EffectsField::ChorusDepth => HostParameter::Float(&group.chorus_depth),
        EffectsField::ChorusMix => HostParameter::Float(&group.chorus_mix),
        EffectsField::DelayOn => HostParameter::Bool(&group.delay_on),
        EffectsField::DelayTime => HostParameter::Float(&group.delay_time),
        EffectsField::DelayFeedback => HostParameter::Float(&group.delay_feedback),
        EffectsField::DelayMix => HostParameter::Float(&group.delay_mix),
        EffectsField::DelayPingPong => HostParameter::Bool(&group.delay_pingpong),
        EffectsField::ReverbOn => HostParameter::Bool(&group.reverb_on),
        EffectsField::ReverbSize => HostParameter::Float(&group.reverb_size),
        EffectsField::ReverbDamp => HostParameter::Float(&group.reverb_damp),
        EffectsField::ReverbMix => HostParameter::Float(&group.reverb_mix),
    }
}

impl HostParameter<'_> {
    pub fn as_ptr(self) -> ParamPtr {
        match self {
            Self::Float(p) => p.as_ptr(),
            Self::Int(p) => p.as_ptr(),
            Self::Bool(p) => p.as_ptr(),
            Self::Waveform(p) => p.as_ptr(),
            Self::FilterMode(p) => p.as_ptr(),
        }
    }
    pub fn read_effective(self) -> ParameterValue {
        match self {
            Self::Float(p) => ParameterValue::Float(p.value()),
            Self::Int(p) => ParameterValue::Int(p.value()),
            Self::Bool(p) => ParameterValue::Bool(p.value()),
            Self::Waveform(p) => ParameterValue::Waveform(p.value()),
            Self::FilterMode(p) => ParameterValue::FilterMode(p.value()),
        }
    }
    fn parse(self, value: &Value) -> Result<ParameterValue, String> {
        match self {
            Self::Float(_) => as_f32(value).map(ParameterValue::Float),
            Self::Int(_) => as_i32(value).map(ParameterValue::Int),
            Self::Bool(_) => as_bool(value).map(ParameterValue::Bool),
            Self::Waveform(_) => parse_wave(value.as_str().ok_or("expected a waveform name")?)
                .map(ParameterValue::Waveform),
            Self::FilterMode(_) => parse_mode(value.as_str().ok_or("expected a filter mode")?)
                .map(ParameterValue::FilterMode),
        }
    }
    fn normalized(self, value: ParameterValue) -> Result<f32, String> {
        match (self, value) {
            (Self::Float(p), ParameterValue::Float(value)) if value.is_finite() => {
                Ok(p.preview_normalized(value))
            }
            (Self::Bool(p), ParameterValue::Bool(value)) => Ok(p.preview_normalized(value)),
            (Self::Int(p), ParameterValue::Int(value)) => {
                // Nice-plug's integer normalization subtracts the minimum in
                // i32 before clamping. Clamp first to avoid overflow for valid
                // i32 extremes while preserving finite out-of-range behavior.
                let value = value.clamp(p.preview_plain(0.0), p.preview_plain(1.0));
                Ok(p.preview_normalized(value))
            }
            (Self::Waveform(p), ParameterValue::Waveform(value)) => Ok(p.preview_normalized(value)),
            (Self::FilterMode(p), ParameterValue::FilterMode(value)) => {
                Ok(p.preview_normalized(value))
            }
            _ => Err("parameter value has the wrong type or is nonfinite".into()),
        }
    }
    fn metadata(self) -> ParameterMetadata {
        let (kind, min, max, default, choices, aliases) = match self {
            Self::Float(p) => (
                ParameterKind::Float,
                Some(f64::from(p.preview_plain(0.0))),
                Some(f64::from(p.preview_plain(1.0))),
                json!(p.default_plain_value()),
                &[][..],
                &[][..],
            ),
            Self::Int(p) => (
                ParameterKind::Integer,
                Some(f64::from(p.preview_plain(0.0))),
                Some(f64::from(p.preview_plain(1.0))),
                json!(p.default_plain_value()),
                &[][..],
                &[][..],
            ),
            Self::Bool(p) => (
                ParameterKind::Bool,
                None,
                None,
                json!(p.default_plain_value()),
                BOOL_CHOICES,
                &[][..],
            ),
            Self::Waveform(p) => (
                ParameterKind::Waveform,
                None,
                None,
                json!(wave_to_id(p.default_plain_value())),
                Waveform::ids().expect("stable waveform IDs"),
                WAVE_ALIASES,
            ),
            Self::FilterMode(p) => (
                ParameterKind::FilterMode,
                None,
                None,
                json!(mode_to_id(p.default_plain_value())),
                FilterMode::ids().expect("stable filter IDs"),
                MODE_ALIASES,
            ),
        };
        ParameterMetadata {
            kind,
            min,
            max,
            default,
            choices,
            aliases,
        }
    }
}

const BOOL_CHOICES: &[&str] = &["off", "on"];
const WAVE_ALIASES: &[(&str, &str)] = &[
    ("sin", "sine"),
    ("sqr", "square"),
    ("tri", "triangle"),
    ("saw", "sawtooth"),
];
const MODE_ALIASES: &[(&str, &str)] = &[("lp", "lowpass"), ("hp", "highpass"), ("bp", "bandpass")];

pub fn wave_to_id(value: Waveform) -> &'static str {
    Waveform::ids().expect("stable waveform IDs")[value.to_index()]
}
pub fn mode_to_id(value: FilterMode) -> &'static str {
    FilterMode::ids().expect("stable filter IDs")[value.to_index()]
}
fn enum_name<'a>(name: &'a str, aliases: &[(&str, &'a str)]) -> &'a str {
    aliases
        .iter()
        .find(|(alias, _)| *alias == name)
        .map_or(name, |(_, canonical)| *canonical)
}
pub fn parse_wave(name: &str) -> Result<Waveform, String> {
    let lowered = name.trim().to_lowercase();
    let canonical = enum_name(&lowered, WAVE_ALIASES);
    Waveform::ids()
        .expect("stable waveform IDs")
        .iter()
        .position(|id| *id == canonical)
        .map(Waveform::from_index)
        .ok_or_else(|| "expected a waveform name (sine/square/triangle/sawtooth)".into())
}
pub fn parse_mode(name: &str) -> Result<FilterMode, String> {
    let lowered = name.trim().to_lowercase().replace([' ', '_', '-'], "");
    let canonical = enum_name(&lowered, MODE_ALIASES);
    FilterMode::ids()
        .expect("stable filter IDs")
        .iter()
        .position(|id| *id == canonical)
        .map(FilterMode::from_index)
        .ok_or_else(|| "expected a filter mode (lowpass/highpass/bandpass/notch)".into())
}

/// One-shot control gesture; continuous knob drags keep their own lifetime.
pub fn emit_set<P: Param>(param: &P, plain: P::Plain, emit: &mut impl FnMut(RawParamEvent)) {
    emit_normalized(param.as_ptr(), param.preview_normalized(plain), emit);
}
fn emit_normalized(ptr: ParamPtr, normalized: f32, emit: &mut impl FnMut(RawParamEvent)) {
    emit(RawParamEvent::BeginSetParameter(ptr));
    emit(RawParamEvent::SetParameterNormalized(ptr, normalized));
    emit(RawParamEvent::EndSetParameter(ptr));
}

/// Immutable parsed payload plus the raw adapter input used for revalidation at
/// the identified UI mutation boundary. Resolving readback never emits gestures.
#[derive(Clone, Debug)]
pub struct ParameterWrite {
    name: String,
    value: Value,
    id: ParameterId,
    parsed: ParameterValue,
    normalized: f32,
}
impl ParameterWrite {
    pub fn new(params: &SineParams, name: &str, value: &Value) -> Result<Self, String> {
        let descriptor = CATALOG
            .iter()
            .find(|descriptor| descriptor.name == name)
            .ok_or_else(|| format!("unknown parameter '{name}'"))?;
        let parameter = descriptor.host_parameter(params);
        let parsed = parameter.parse(value)?;
        let normalized = parameter.normalized(parsed)?;
        Ok(Self {
            name: name.into(),
            value: value.clone(),
            id: descriptor.id,
            parsed,
            normalized,
        })
    }
    pub fn from_value(
        params: &SineParams,
        id: ParameterId,
        value: ParameterValue,
    ) -> Result<Self, String> {
        let normalized = id.descriptor().host_parameter(params).normalized(value)?;
        Ok(Self {
            name: id.descriptor().name.into(),
            value: value.to_json(),
            id,
            parsed: value,
            normalized,
        })
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn value(&self) -> &Value {
        &self.value
    }
    pub fn parsed(&self) -> ParameterValue {
        self.parsed
    }
    #[cfg(test)]
    pub(crate) fn with_raw_value_for_test(mut self, value: Value) -> Self {
        // Deliberately corrupt only a test payload to exercise full revalidation
        // before any member of a queued batch emits a host gesture.
        self.value = value;
        self
    }
    pub fn id(&self) -> ParameterId {
        self.id
    }
    pub fn normalized(&self) -> f32 {
        self.normalized
    }
    pub fn emit(
        &self,
        params: &SineParams,
        emit: &mut impl FnMut(RawParamEvent),
    ) -> Result<(), String> {
        // Raw DTO fields can be reconstructed by compatibility adapters. Verify
        // them again rather than trusting a changed name/value alongside parsed data.
        let validated = Self::new(params, &self.name, &self.value)?;
        let parameter = validated.id().descriptor().host_parameter(params);
        emit_normalized(
            parameter.as_ptr(),
            parameter.normalized(validated.parsed)?,
            emit,
        );
        Ok(())
    }
    pub fn is_applied(&self, params: &SineParams) -> bool {
        let parameter = self.id().descriptor().host_parameter(params);
        // Borrowed typed parameters keep the pointer's owner alive throughout
        // this single atomic observation. Nothing is stored for later use.
        let current = unsafe { parameter.as_ptr().unmodulated_normalized_value() };
        (current - self.normalized()).abs() <= 1.0e-6
    }
    #[cfg(test)]
    pub(crate) fn matches_value(&self, params: &SineParams, value: &Value) -> bool {
        Self::new(params, self.id.descriptor().name, value)
            .is_ok_and(|observed| (observed.normalized - self.normalized).abs() <= 1.0e-6)
    }
}

#[cfg(test)]
#[path = "parameter_access_tests.rs"]
mod tests;
/// Read a JSON value as `f32`, accepting both numbers and numeric strings.
fn as_f32(v: &Value) -> Result<f32, String> {
    let number = if let Some(n) = v.as_f64() {
        n as f32
    } else {
        v.as_str()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .ok_or_else(|| "expected a number".to_string())?
    };
    if !number.is_finite() {
        return Err("number must be finite and fit in f32".to_string());
    }
    Ok(number)
}

/// Read a JSON value as a boolean switch, accepting booleans and their common
/// `on`/`off` (or `1`/`0`) spellings.
fn as_bool(v: &Value) -> Result<bool, String> {
    if let Some(value) = v.as_bool() {
        return Ok(value);
    }
    match v.as_str().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("true" | "on" | "1") => Ok(true),
        Some("false" | "off" | "0") => Ok(false),
        _ => Err("expected a boolean (true/false or on/off)".to_string()),
    }
}

/// Read a JSON value as `i32`, accepting numbers and numeric strings.
fn as_i32(v: &Value) -> Result<i32, String> {
    if let Some(n) = v.as_i64() {
        return i32::try_from(n).map_err(|_| "integer must fit in i32".to_string());
    }
    if let Some(n) = v.as_f64() {
        // Keep historical numeric rounding (nearest, ties away from zero),
        // but reject overflow instead of silently saturating or wrapping.
        let rounded = n.round();
        if !(i32::MIN as f64..=i32::MAX as f64).contains(&rounded) {
            return Err("integer must be finite and fit in i32".to_string());
        }
        return Ok(rounded as i32);
    }
    v.as_str()
        .and_then(|s| s.trim().parse::<i32>().ok())
        .ok_or_else(|| "expected an integer".to_string())
}
