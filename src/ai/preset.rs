//! Preset capture/apply and on-disk JSON storage.
//!
//! [`PresetData`] is a flat, serializable snapshot of every synth parameter. It
//! is the format for `presets/<name>.json` files and the payload returned by the
//! `get_state` tool. `capture` reads the live parameters; `apply` writes them
//! back by emitting [`RawParamEvent`]s.

use crate::SineParams;
use crate::ai::bridge::{ParameterWrite, emit_set, id_to_mode, id_to_wave, mode_to_id, wave_to_id};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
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
}

impl PresetData {
    /// Read the live parameter values into a snapshot.
    pub fn capture(p: &SineParams) -> Self {
        Self {
            name: String::new(),
            schema_version: SCHEMA_VERSION,

            waveform1: wave_to_id(p.osc1.waveform.value()).into(),
            frequency1: p.osc1.frequency.value(),
            detune1: p.osc1.detune.value(),
            phase1: p.osc1.phase.value(),
            gain1: p.osc1.gain.value(),
            octave1: p.osc1.octave.value(),
            unison_voices1: p.osc1.unison_voices.value(),
            unison_detune1: p.osc1.unison_detune.value(),
            unison_blend1: p.osc1.unison_blend.value(),
            unison_volume1: p.osc1.unison_volume.value(),

            waveform2: wave_to_id(p.osc2.waveform.value()).into(),
            frequency2: p.osc2.frequency.value(),
            detune2: p.osc2.detune.value(),
            phase2: p.osc2.phase.value(),
            gain2: p.osc2.gain.value(),
            octave2: p.osc2.octave.value(),
            unison_voices2: p.osc2.unison_voices.value(),
            unison_detune2: p.osc2.unison_detune.value(),
            unison_blend2: p.osc2.unison_blend.value(),
            unison_volume2: p.osc2.unison_volume.value(),

            waveform3: wave_to_id(p.osc3.waveform.value()).into(),
            frequency3: p.osc3.frequency.value(),
            detune3: p.osc3.detune.value(),
            phase3: p.osc3.phase.value(),
            gain3: p.osc3.gain.value(),
            octave3: p.osc3.octave.value(),
            unison_voices3: p.osc3.unison_voices.value(),
            unison_detune3: p.osc3.unison_detune.value(),
            unison_blend3: p.osc3.unison_blend.value(),
            unison_volume3: p.osc3.unison_volume.value(),

            filter_mode: mode_to_id(p.filter.mode.value()).into(),
            filter_cutoff: p.filter.cutoff.value(),
            filter_resonance: p.filter.resonance.value(),
            filter_drive: p.filter.drive.value(),
            filter_env_amount: p.filter.env_amount.value(),

            attack: p.adsr.attack.value(),
            decay: p.adsr.decay.value(),
            sustain: p.adsr.sustain.value(),
            release: p.adsr.release.value(),

            filter_attack: p.filter_env.attack.value(),
            filter_decay: p.filter_env.decay.value(),
            filter_sustain: p.filter_env.sustain.value(),
            filter_release: p.filter_env.release.value(),
        }
    }

    /// Apply this snapshot to the live parameters by emitting `RawParamEvent`s.
    pub fn apply(
        &self,
        p: &SineParams,
        emit: &mut impl FnMut(RawParamEvent),
    ) -> Result<(), String> {
        // Validate the entire snapshot before the first gesture, including
        // fields near the end that previously allowed partial invalid loads.
        self.writes(p)?;
        emit_set(&p.osc1.waveform, id_to_wave(&self.waveform1), emit);
        emit_set(&p.osc1.frequency, self.frequency1, emit);
        emit_set(&p.osc1.detune, self.detune1, emit);
        emit_set(&p.osc1.phase, self.phase1, emit);
        emit_set(&p.osc1.gain, self.gain1, emit);
        emit_set(&p.osc1.octave, self.octave1, emit);
        emit_set(&p.osc1.unison_voices, self.unison_voices1, emit);
        emit_set(&p.osc1.unison_detune, self.unison_detune1, emit);
        emit_set(&p.osc1.unison_blend, self.unison_blend1, emit);
        emit_set(&p.osc1.unison_volume, self.unison_volume1, emit);

        emit_set(&p.osc2.waveform, id_to_wave(&self.waveform2), emit);
        emit_set(&p.osc2.frequency, self.frequency2, emit);
        emit_set(&p.osc2.detune, self.detune2, emit);
        emit_set(&p.osc2.phase, self.phase2, emit);
        emit_set(&p.osc2.gain, self.gain2, emit);
        emit_set(&p.osc2.octave, self.octave2, emit);
        emit_set(&p.osc2.unison_voices, self.unison_voices2, emit);
        emit_set(&p.osc2.unison_detune, self.unison_detune2, emit);
        emit_set(&p.osc2.unison_blend, self.unison_blend2, emit);
        emit_set(&p.osc2.unison_volume, self.unison_volume2, emit);

        emit_set(&p.osc3.waveform, id_to_wave(&self.waveform3), emit);
        emit_set(&p.osc3.frequency, self.frequency3, emit);
        emit_set(&p.osc3.detune, self.detune3, emit);
        emit_set(&p.osc3.phase, self.phase3, emit);
        emit_set(&p.osc3.gain, self.gain3, emit);
        emit_set(&p.osc3.octave, self.octave3, emit);
        emit_set(&p.osc3.unison_voices, self.unison_voices3, emit);
        emit_set(&p.osc3.unison_detune, self.unison_detune3, emit);
        emit_set(&p.osc3.unison_blend, self.unison_blend3, emit);
        emit_set(&p.osc3.unison_volume, self.unison_volume3, emit);

        emit_set(&p.filter.mode, id_to_mode(&self.filter_mode), emit);
        emit_set(&p.filter.cutoff, self.filter_cutoff, emit);
        emit_set(&p.filter.resonance, self.filter_resonance, emit);
        emit_set(&p.filter.drive, self.filter_drive, emit);
        emit_set(&p.filter.env_amount, self.filter_env_amount, emit);

        emit_set(&p.adsr.attack, self.attack, emit);
        emit_set(&p.adsr.decay, self.decay, emit);
        emit_set(&p.adsr.sustain, self.sustain, emit);
        emit_set(&p.adsr.release, self.release, emit);

        emit_set(&p.filter_env.attack, self.filter_attack, emit);
        emit_set(&p.filter_env.decay, self.filter_decay, emit);
        emit_set(&p.filter_env.sustain, self.filter_sustain, emit);
        emit_set(&p.filter_env.release, self.filter_release, emit);
        Ok(())
    }

    pub fn writes(&self, p: &SineParams) -> Result<Vec<ParameterWrite>, String> {
        if self.schema_version > SCHEMA_VERSION {
            return Err(format!(
                "preset '{}' uses schema version {} but this build supports up to {SCHEMA_VERSION}",
                self.name, self.schema_version
            ));
        }
        let value = serde_json::to_value(self).map_err(|e| format!("serialize preset: {e}"))?;
        let object = value.as_object().ok_or("expected complete preset object")?;
        object
            .iter()
            .filter(|(name, _)| !["name", "schema_version"].contains(&name.as_str()))
            .map(|(name, value)| ParameterWrite::new(p, name, value))
            .collect()
    }
}

// --- Disk storage -----------------------------------------------------------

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
    let Ok(entries) = std::fs::read_dir(&dir) else {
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
