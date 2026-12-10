//! Preset capture/apply and on-disk JSON storage.
//!
//! [`PresetData`] is a flat, serializable snapshot of every synth parameter. It
//! is the format for `presets/<name>.json` files and the payload returned by the
//! `get_state` tool. `capture` reads the live parameters; `apply` writes them
//! back by emitting host parameter gestures.

use crate::SineParams;
use crate::parameter_access::{ParameterId, ParameterValue, ParameterWrite};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
#[cfg(test)]
use vizia_plug::widgets::RawParamEvent;

const SCHEMA_VERSION: u32 = 2;
pub(crate) const MAX_PRESET_BYTES: usize = 1024 * 1024;

// Defaults for the v2 filter-envelope fields so v1 presets (which lack them)
// still load. `filter_env_amount` defaults to 0 (envelope disabled), and the
// ADSR defaults mirror `AdsrParams::default` so enabling it later is musical.
fn d_attack() -> f32 {
    0.01
}
fn d_decay() -> f32 {
    0.5
}
fn d_sustain() -> f32 {
    0.7
}
fn d_release() -> f32 {
    1.0
}

// Defaults for the v2 effects fields so presets saved before the Effects tab
// still load with every effect bypassed. `preset_tests` keeps them in sync with
// `EffectsParams::default`.
fn d_fx_off() -> bool {
    false
}
fn d_fx_dist_drive() -> f32 {
    0.3
}
fn d_fx_dist_mix() -> f32 {
    1.0
}
fn d_fx_fl_rate() -> f32 {
    0.5
}
fn d_fx_fl_depth() -> f32 {
    0.5
}
fn d_fx_fl_fb() -> f32 {
    0.5
}
fn d_fx_fl_mix() -> f32 {
    0.5
}
fn d_fx_ch_rate() -> f32 {
    0.8
}
fn d_fx_ch_depth() -> f32 {
    0.5
}
fn d_fx_ch_mix() -> f32 {
    0.5
}
fn d_fx_dly_time() -> f32 {
    350.0
}
fn d_fx_dly_fb() -> f32 {
    0.35
}
fn d_fx_dly_mix() -> f32 {
    0.3
}
fn d_fx_rev_size() -> f32 {
    0.5
}
fn d_fx_rev_damp() -> f32 {
    0.5
}
fn d_fx_rev_mix() -> f32 {
    0.3
}

/// A complete, serializable snapshot of the synth's parameters.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PresetData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub schema_version: u32,

    // --- Oscillator 1 ---
    pub waveform1: String,
    pub frequency1: f32,
    pub detune1: f32,
    pub phase1: f32,
    pub gain1: f32,
    pub octave1: i32,
    pub unison_voices1: i32,
    pub unison_detune1: f32,
    pub unison_blend1: f32,
    pub unison_volume1: f32,
    #[serde(default)]
    pub unison_spread1: f32,

    // --- Oscillator 2 ---
    pub waveform2: String,
    pub frequency2: f32,
    pub detune2: f32,
    pub phase2: f32,
    pub gain2: f32,
    pub octave2: i32,
    pub unison_voices2: i32,
    pub unison_detune2: f32,
    pub unison_blend2: f32,
    pub unison_volume2: f32,
    #[serde(default)]
    pub unison_spread2: f32,

    // --- Oscillator 3 ---
    pub waveform3: String,
    pub frequency3: f32,
    pub detune3: f32,
    pub phase3: f32,
    pub gain3: f32,
    pub octave3: i32,
    pub unison_voices3: i32,
    pub unison_detune3: f32,
    pub unison_blend3: f32,
    pub unison_volume3: f32,
    #[serde(default)]
    pub unison_spread3: f32,

    // --- Filter ---
    pub filter_mode: String,
    pub filter_cutoff: f32,
    pub filter_resonance: f32,
    pub filter_drive: f32,
    #[serde(default)]
    pub filter_env_amount: f32,

    // --- Envelope (ADSR) ---
    pub attack: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,

    // --- Filter envelope (ADSR) ---
    #[serde(default = "d_attack")]
    pub filter_attack: f32,
    #[serde(default = "d_decay")]
    pub filter_decay: f32,
    #[serde(default = "d_sustain")]
    pub filter_sustain: f32,
    #[serde(default = "d_release")]
    pub filter_release: f32,

    // --- Effects (missing in older presets: bypassed defaults) ---
    #[serde(default = "d_fx_off")]
    pub fx_dist_on: bool,
    #[serde(default = "d_fx_dist_drive")]
    pub fx_dist_drive: f32,
    #[serde(default = "d_fx_dist_mix")]
    pub fx_dist_mix: f32,

    #[serde(default = "d_fx_off")]
    pub fx_fl_on: bool,
    #[serde(default = "d_fx_fl_rate")]
    pub fx_fl_rate: f32,
    #[serde(default = "d_fx_fl_depth")]
    pub fx_fl_depth: f32,
    #[serde(default = "d_fx_fl_fb")]
    pub fx_fl_fb: f32,
    #[serde(default = "d_fx_fl_mix")]
    pub fx_fl_mix: f32,

    #[serde(default = "d_fx_off")]
    pub fx_ch_on: bool,
    #[serde(default = "d_fx_ch_rate")]
    pub fx_ch_rate: f32,
    #[serde(default = "d_fx_ch_depth")]
    pub fx_ch_depth: f32,
    #[serde(default = "d_fx_ch_mix")]
    pub fx_ch_mix: f32,

    #[serde(default = "d_fx_off")]
    pub fx_dly_on: bool,
    #[serde(default = "d_fx_dly_time")]
    pub fx_dly_time: f32,
    #[serde(default = "d_fx_dly_fb")]
    pub fx_dly_fb: f32,
    #[serde(default = "d_fx_dly_mix")]
    pub fx_dly_mix: f32,
    #[serde(default)]
    pub fx_dly_pingpong: bool,

    #[serde(default = "d_fx_off")]
    pub fx_rev_on: bool,
    #[serde(default = "d_fx_rev_size")]
    pub fx_rev_size: f32,
    #[serde(default = "d_fx_rev_damp")]
    pub fx_rev_damp: f32,
    #[serde(default = "d_fx_rev_mix")]
    pub fx_rev_mix: f32,
}

// The flat serialized DTO remains the saved-format compatibility boundary.
// This is its sole field-to-catalog adapter; capture and complete application
// share the same order instead of maintaining independent host-field mappings.
macro_rules! preset_adapter {
    ($($field:ident: $id:ident => $kind:ident),+ $(,)?) => {
        impl PresetData {
            /// Read effective live values, including host modulation, into the
            /// historical flat snapshot. This is not a simultaneous host read.
            pub fn capture(p: &SineParams) -> Self {
                Self {
                    name: String::new(),
                    schema_version: SCHEMA_VERSION,
                    $($field: preset_adapter!(@read $kind p, ParameterId::$id),)+
                }
            }

            /// Validate the entire preset before emitting the existing
            /// Begin/Set/End host gestures in historical application order.
            #[cfg(test)]
            pub fn apply(
                &self,
                p: &SineParams,
                emit: &mut impl FnMut(RawParamEvent),
            ) -> Result<(), String> {
                let writes = self.writes(p)?;
                for write in writes {
                    write.emit(p, emit)?;
                }
                Ok(())
            }

            pub fn writes(&self, p: &SineParams) -> Result<Vec<ParameterWrite>, String> {
                if self.schema_version > SCHEMA_VERSION {
                    return Err(format!(
                        "preset '{}' uses schema version {} but this build supports up to {SCHEMA_VERSION}",
                        self.name, self.schema_version
                    ));
                }
                let mut writes = Vec::with_capacity(ParameterId::ALL.len());
                $(writes.push(preset_adapter!(@write $kind p, ParameterId::$id, self.$field)?);)+
                Ok(writes)
            }
        }
    };
    (@write float $p:ident, $id:expr, $value:expr) => {
        ParameterWrite::from_value($p, $id, ParameterValue::Float($value))
    };
    (@write int $p:ident, $id:expr, $value:expr) => {
        ParameterWrite::from_value($p, $id, ParameterValue::Int($value))
    };
    (@write bool $p:ident, $id:expr, $value:expr) => {
        ParameterWrite::from_value($p, $id, ParameterValue::Bool($value))
    };
    (@write enum $p:ident, $id:expr, $value:expr) => {
        ParameterWrite::new($p, $id.descriptor().name, &serde_json::json!($value))
    };
    (@read float $p:ident, $id:expr) => {
        match $id.read_effective($p) {
            ParameterValue::Float(value) => value,
            _ => unreachable!("preset float field mapped to a different catalog type"),
        }
    };
    (@read int $p:ident, $id:expr) => {
        match $id.read_effective($p) {
            ParameterValue::Int(value) => value,
            _ => unreachable!("preset integer field mapped to a different catalog type"),
        }
    };
    (@read bool $p:ident, $id:expr) => {
        match $id.read_effective($p) {
            ParameterValue::Bool(value) => value,
            _ => unreachable!("preset bool field mapped to a different catalog type"),
        }
    };
    (@read enum $p:ident, $id:expr) => {
        match $id.read_effective($p).to_json() {
            serde_json::Value::String(value) => value,
            _ => unreachable!("preset enum field mapped to a different catalog type"),
        }
    };
}

preset_adapter! {
    waveform1: Waveform1 => enum,
    frequency1: Frequency1 => float,
    detune1: Detune1 => float,
    phase1: Phase1 => float,
    gain1: Gain1 => float,
    octave1: Octave1 => int,
    unison_voices1: UnisonVoices1 => int,
    unison_detune1: UnisonDetune1 => float,
    unison_blend1: UnisonBlend1 => float,
    unison_volume1: UnisonVolume1 => float,
    unison_spread1: UnisonSpread1 => float,
    waveform2: Waveform2 => enum,
    frequency2: Frequency2 => float,
    detune2: Detune2 => float,
    phase2: Phase2 => float,
    gain2: Gain2 => float,
    octave2: Octave2 => int,
    unison_voices2: UnisonVoices2 => int,
    unison_detune2: UnisonDetune2 => float,
    unison_blend2: UnisonBlend2 => float,
    unison_volume2: UnisonVolume2 => float,
    unison_spread2: UnisonSpread2 => float,
    waveform3: Waveform3 => enum,
    frequency3: Frequency3 => float,
    detune3: Detune3 => float,
    phase3: Phase3 => float,
    gain3: Gain3 => float,
    octave3: Octave3 => int,
    unison_voices3: UnisonVoices3 => int,
    unison_detune3: UnisonDetune3 => float,
    unison_blend3: UnisonBlend3 => float,
    unison_volume3: UnisonVolume3 => float,
    unison_spread3: UnisonSpread3 => float,
    filter_mode: FilterMode => enum,
    filter_cutoff: FilterCutoff => float,
    filter_resonance: FilterResonance => float,
    filter_drive: FilterDrive => float,
    filter_env_amount: FilterEnvAmount => float,
    attack: Attack => float,
    decay: Decay => float,
    sustain: Sustain => float,
    release: Release => float,
    filter_attack: FilterAttack => float,
    filter_decay: FilterDecay => float,
    filter_sustain: FilterSustain => float,
    filter_release: FilterRelease => float,
    fx_dist_on: FxDistOn => bool,
    fx_dist_drive: FxDistDrive => float,
    fx_dist_mix: FxDistMix => float,
    fx_fl_on: FxFlOn => bool,
    fx_fl_rate: FxFlRate => float,
    fx_fl_depth: FxFlDepth => float,
    fx_fl_fb: FxFlFb => float,
    fx_fl_mix: FxFlMix => float,
    fx_ch_on: FxChOn => bool,
    fx_ch_rate: FxChRate => float,
    fx_ch_depth: FxChDepth => float,
    fx_ch_mix: FxChMix => float,
    fx_dly_on: FxDlyOn => bool,
    fx_dly_time: FxDlyTime => float,
    fx_dly_fb: FxDlyFb => float,
    fx_dly_mix: FxDlyMix => float,
    fx_dly_pingpong: FxDlyPingpong => bool,
    fx_rev_on: FxRevOn => bool,
    fx_rev_size: FxRevSize => float,
    fx_rev_damp: FxRevDamp => float,
    fx_rev_mix: FxRevMix => float,
}

/// `<config-dir>/TripleOscSynth`, falling back to `./TripleOscSynth` if the OS
/// config dir is unavailable.
pub fn app_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("TripleOscSynth")
}

pub fn presets_dir() -> PathBuf {
    app_dir().join("presets")
}

fn sanitize(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Capture the current params and write `presets/<name>.json`.
pub fn save(p: &SineParams, name: &str) -> Result<PathBuf, String> {
    save_in(&presets_dir(), p, name)
}

pub(crate) fn save_in(dir: &Path, p: &SineParams, name: &str) -> Result<PathBuf, String> {
    let mut data = PresetData::capture(p);
    data.name = name.to_string();
    save_snapshot_in(dir, &data)
}

pub(crate) fn save_snapshot_in(dir: &Path, data: &PresetData) -> Result<PathBuf, String> {
    data.writes(&SineParams::default())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("create presets dir: {e}"))?;
    let path = dir.join(format!("{}.json", sanitize(&data.name)));
    let json = serde_json::to_string_pretty(&data).map_err(|e| format!("serialize: {e}"))?;
    std::fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(path)
}

/// Read `presets/<name>.json` into a [`PresetData`].
pub fn load(name: &str) -> Result<PresetData, String> {
    load_in(&presets_dir(), name)
}

pub(crate) fn load_in(dir: &Path, name: &str) -> Result<PresetData, String> {
    let path = dir.join(format!("{}.json", sanitize(name)));
    let file = std::fs::File::open(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let text = read_preset_text(file, &path)?;
    let data: PresetData =
        serde_json::from_str(&text).map_err(|e| format!("parse {}: {e}", path.display()))?;
    data.writes(&SineParams::default())?;
    Ok(data)
}

/// The extra sentinel byte detects overflow even if a preset grows during the
/// read. Cap before UTF-8 decoding and JSON parsing; metadata alone is not a cap.
fn read_preset_text(reader: impl Read, path: &Path) -> Result<String, String> {
    let mut bytes = Vec::new();
    reader
        .take((MAX_PRESET_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("read {}: {error}", path.display()))?;
    if bytes.len() > MAX_PRESET_BYTES {
        return Err(format!(
            "preset {} exceeds the 1 MiB input limit",
            path.display()
        ));
    }
    String::from_utf8(bytes).map_err(|error| format!("read {}: {error}", path.display()))
}

/// Names (file stems) of all saved presets.
pub fn list() -> Vec<String> {
    list_in(&presets_dir())
}

pub(crate) fn list_in(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) == Some("json") {
                path.file_stem().map(|s| s.to_string_lossy().to_string())
            } else {
                None
            }
        })
        .collect();
    names.sort();
    names
}

#[cfg(test)]
#[path = "preset_tests.rs"]
mod tests;
