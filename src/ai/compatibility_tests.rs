//! Independent saved-format fixtures captured before the reliability fixes.

use super::preset::PresetData;
use crate::SineParams;
use crate::parameter_access::CATALOG;
use nice_plug::prelude::Params;
use serde_json::{Value, json};
use vizia_plug::widgets::RawParamEvent;

// Explicit historical names, independent of the bridge/catalog implementation.
const FIELD_IDS: [(&str, &str); 43] = [
    ("waveform1", "osc1_waveform"),
    ("frequency1", "osc1_freq"),
    ("detune1", "osc1_detune"),
    ("phase1", "osc1_phase"),
    ("gain1", "osc1_gain"),
    ("octave1", "osc1_octave"),
    ("unison_voices1", "osc1_unison_voices"),
    ("unison_detune1", "osc1_unison_detune"),
    ("unison_blend1", "osc1_unison_blend"),
    ("unison_volume1", "osc1_unison_volume"),
    ("waveform2", "osc2_waveform"),
    ("frequency2", "osc2_freq"),
    ("detune2", "osc2_detune"),
    ("phase2", "osc2_phase"),
    ("gain2", "osc2_gain"),
    ("octave2", "osc2_octave"),
    ("unison_voices2", "osc2_unison_voices"),
    ("unison_detune2", "osc2_unison_detune"),
    ("unison_blend2", "osc2_unison_blend"),
    ("unison_volume2", "osc2_unison_volume"),
    ("waveform3", "osc3_waveform"),
    ("frequency3", "osc3_freq"),
    ("detune3", "osc3_detune"),
    ("phase3", "osc3_phase"),
    ("gain3", "osc3_gain"),
    ("octave3", "osc3_octave"),
    ("unison_voices3", "osc3_unison_voices"),
    ("unison_detune3", "osc3_unison_detune"),
    ("unison_blend3", "osc3_unison_blend"),
    ("unison_volume3", "osc3_unison_volume"),
    ("filter_mode", "filter_mode"),
    ("filter_cutoff", "filter_cutoff"),
    ("filter_resonance", "filter_resonance"),
    ("filter_drive", "filter_drive"),
    ("filter_env_amount", "filter_env_amount"),
    ("attack", "attack"),
    ("decay", "decay"),
    ("sustain", "sustain"),
    ("release", "release"),
    ("filter_attack", "fenv_attack"),
    ("filter_decay", "fenv_decay"),
    ("filter_sustain", "fenv_sustain"),
    ("filter_release", "fenv_release"),
];

const PLUCK: &str = include_str!("../../tests/fixtures/preset-v2-pluck.json");
const BASS: &str = include_str!("../../tests/fixtures/preset-v1-bass.json");
const UNVERSIONED: &str = include_str!("../../tests/fixtures/preset-unversioned-bass.json");

fn host_gestures(preset: &PresetData) -> Value {
    let params = SineParams::default();
    let ids = params.param_map();
    let mut events = Vec::new();
    preset
        .apply(&params, &mut |event| events.push(event))
        .unwrap();
    assert_eq!(events.len(), CATALOG.len() * 3);
    let mut values = serde_json::Map::new();
    for gesture in events.as_chunks::<3>().0 {
        let (
            RawParamEvent::BeginSetParameter(begin),
            RawParamEvent::SetParameterNormalized(set, normalized),
            RawParamEvent::EndSetParameter(end),
        ) = (&gesture[0], &gesture[1], &gesture[2])
        else {
            panic!("unbalanced preset gesture");
        };
        assert_eq!(begin, set);
        assert_eq!(set, end);
        let (id, _, _) = ids.iter().find(|(_, pointer, _)| pointer == set).unwrap();
        assert!(values.insert(id.clone(), json!(normalized)).is_none());
    }
    Value::Object(values)
}

#[test]
fn nondefault_v2_fixture_preserves_flat_names_and_host_gestures() {
    let preset: PresetData = serde_json::from_str(PLUCK).unwrap();
    let serialized = serde_json::to_value(&preset).unwrap();
    let original: Value = serde_json::from_str(PLUCK).unwrap();
    for (field, expected) in original.as_object().unwrap() {
        let actual = &serialized[field];
        if let (Some(actual), Some(expected)) = (actual.as_f64(), expected.as_f64()) {
            assert_eq!(actual as f32, expected as f32, "{field}");
        } else {
            assert_eq!(actual, expected, "{field}");
        }
    }
    let mut names: Vec<_> = serialized
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    names.sort_unstable();
    let mut expected: Vec<_> = FIELD_IDS.iter().map(|(field, _)| *field).collect();
    // Effects were added later; historical presets gain them at their defaults.
    expected.extend(effect_names());
    expected.extend([
        "name",
        "schema_version",
        "tags",
        "category",
        "favorite",
        "provenance",
    ]);
    expected.sort_unstable();
    assert_eq!(names, expected);
    assert_gesture_fixture("pluck", &preset);
}

#[test]
fn nondefault_v1_and_unversioned_fixtures_preserve_historical_defaults() {
    for (text, schema, name) in [(BASS, 1, "Historical Bass"), (UNVERSIONED, 0, "")] {
        let preset: PresetData = serde_json::from_str(text).unwrap();
        assert_eq!(preset.schema_version, schema);
        assert_eq!(preset.name, name);
        assert_eq!(preset.filter_env_amount, 0.0);
        assert_eq!(preset.filter_attack, 0.01);
        assert_eq!(preset.filter_decay, 0.5);
        assert_eq!(preset.filter_sustain, 0.7);
        assert_eq!(preset.filter_release, 1.0);
        assert_gesture_fixture("bass", &preset);
    }
}

fn assert_gesture_fixture(name: &str, preset: &PresetData) {
    let expected: Value = serde_json::from_str(include_str!(
        "../../tests/fixtures/preset-host-gestures.json"
    ))
    .unwrap();
    let actual = host_gestures(preset);
    let expected = expected[name].as_object().unwrap();
    assert_eq!(
        actual.as_object().unwrap().len(),
        expected.len() + effect_names().count()
    );
    assert_effects_at_defaults(&actual);
    for (_, id) in FIELD_IDS {
        let actual = actual[id].as_f64().unwrap();
        let expected = expected[id].as_f64().unwrap();
        assert!(
            (actual - expected).abs() <= 1e-6,
            "{name}: {id}: {actual} != {expected}"
        );
    }
}

#[path = "../tests/audio_baseline.rs"]
mod audio_baseline;

/// Catalog names of the effect parameters added after these fixtures.
fn effect_names() -> impl Iterator<Item = &'static str> {
    CATALOG
        .iter()
        .map(|descriptor| descriptor.name)
        .filter(|name| name.starts_with("fx_"))
}

/// Historical presets must leave every effect at its (bypassed) default.
fn assert_effects_at_defaults(actual: &Value) {
    let params = SineParams::default();
    for (id, pointer, _) in params.param_map() {
        if !id.starts_with("fx_") {
            continue;
        }
        // SAFETY: the pointer comes from `params`, which outlives this loop.
        let default = unsafe { pointer.default_normalized_value() };
        let applied = actual[id.as_str()].as_f64().unwrap();
        assert!((applied - f64::from(default)).abs() <= 1e-6, "{id}");
    }
}
