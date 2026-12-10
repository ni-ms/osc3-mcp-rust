//! Independent parameter contracts. Expected values come from the original host
//! definitions and historical flat vocabulary, never from the access catalogue.

use crate::SineParams;
use crate::ai::preset::PresetData;
use crate::parameter_access::{
    CATALOG, ParameterKind, ParameterMetadata, ParameterValue, ParameterWrite,
};
use nice_plug::params::internals::ParamPtr;
use nice_plug::prelude::*;
use serde_json::{Value, json};
use std::collections::HashSet;
use vizia_plug::widgets::RawParamEvent;

// This list deliberately does not consult the catalogue under test.
const FIELD_IDS: [(&str, &str); 67] = [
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
    ("unison_spread1", "osc1_unison_spread"),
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
    ("unison_spread2", "osc2_unison_spread"),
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
    ("unison_spread3", "osc3_unison_spread"),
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
    ("fx_dist_on", "fx_dist_on"),
    ("fx_dist_drive", "fx_dist_drive"),
    ("fx_dist_mix", "fx_dist_mix"),
    ("fx_fl_on", "fx_fl_on"),
    ("fx_fl_rate", "fx_fl_rate"),
    ("fx_fl_depth", "fx_fl_depth"),
    ("fx_fl_fb", "fx_fl_fb"),
    ("fx_fl_mix", "fx_fl_mix"),
    ("fx_ch_on", "fx_ch_on"),
    ("fx_ch_rate", "fx_ch_rate"),
    ("fx_ch_depth", "fx_ch_depth"),
    ("fx_ch_mix", "fx_ch_mix"),
    ("fx_dly_on", "fx_dly_on"),
    ("fx_dly_time", "fx_dly_time"),
    ("fx_dly_fb", "fx_dly_fb"),
    ("fx_dly_mix", "fx_dly_mix"),
    ("fx_dly_pingpong", "fx_dly_pingpong"),
    ("fx_rev_on", "fx_rev_on"),
    ("fx_rev_size", "fx_rev_size"),
    ("fx_rev_damp", "fx_rev_damp"),
    ("fx_rev_mix", "fx_rev_mix"),
];

#[derive(Clone, Copy)]
enum Kind {
    Float { exponent: f32, smoothing: Smoothing },
    Integer,
    Bool,
    Enum,
}

#[derive(Clone, Copy)]
enum Smoothing {
    Linear(f32),
    Logarithmic(f32),
}

struct HostContract {
    id: String,
    group: String,
    min: f32,
    max: f32,
    default: f32,
    unit: &'static str,
    kind: Kind,
}

fn original_host_contracts() -> Vec<HostContract> {
    use Kind::*;
    use Smoothing::*;
    let linear50 = Float {
        exponent: 1.0,
        smoothing: Linear(50.0),
    };
    let logarithmic50 = Float {
        exponent: 1.0,
        smoothing: Logarithmic(50.0),
    };
    let mut expected = Vec::new();
    for (osc, wave, frequency, gain, octave) in [
        (1, 0.0, 440.0, 0.501_187_2, 0.0),
        (2, 3.0, 880.0, 0.251_188_64, -1.0),
        (3, 1.0, 220.0, 0.125_892_55, 1.0),
    ] {
        for (name, min, max, default, unit, kind) in [
            ("waveform", 0.0, 3.0, wave, "", Enum),
            (
                "freq",
                20.0,
                20_000.0,
                frequency,
                "",
                Float {
                    exponent: 0.5,
                    smoothing: Logarithmic(50.0),
                },
            ),
            ("detune", -100.0, 100.0, 0.0, " cents", linear50),
            ("phase", 0.0, 1.0, 0.0, "", linear50),
            ("gain", 0.015_848_932, 1.0, gain, " dB", logarithmic50),
            ("octave", -4.0, 4.0, octave, "", Integer),
            ("unison_voices", 1.0, 8.0, 1.0, " voices", Integer),
            ("unison_detune", 0.0, 50.0, 0.0, " cents", linear50),
            ("unison_blend", 0.0, 1.0, 0.0, "", linear50),
            ("unison_volume", 0.0, 1.0, 1.0, "", linear50),
            ("unison_spread", 0.0, 1.0, 0.0, "", linear50),
        ] {
            expected.push(HostContract {
                id: format!("osc{osc}_{name}"),
                group: format!("Oscillator {osc}"),
                min,
                max,
                default,
                unit,
                kind,
            });
        }
    }
    for (name, min, max, default, unit, kind) in [
        ("mode", 0.0, 3.0, 0.0, "", Enum),
        (
            "cutoff",
            20.0,
            20_000.0,
            20_000.0,
            "",
            Float {
                exponent: 0.25,
                smoothing: Logarithmic(50.0),
            },
        ),
        ("resonance", 0.0, 1.0, 0.0, "%", linear50),
        ("drive", 1.0, 5.0, 1.0, "", linear50),
        ("env_amount", -8.0, 8.0, 0.0, " oct", linear50),
    ] {
        expected.push(HostContract {
            id: format!("filter_{name}"),
            group: "Filter".into(),
            min,
            max,
            default,
            unit,
            kind,
        });
    }
    for (prefix, group) in [("", "Envelope"), ("fenv_", "Filter Envelope")] {
        for (name, min, max, default, unit, exponent) in [
            ("attack", 0.001, 5.0, 0.01, " s", 0.25),
            ("decay", 0.001, 5.0, 0.5, " s", 0.25),
            ("sustain", 0.0, 1.0, 0.7, "%", 1.0),
            ("release", 0.001, 10.0, 1.0, " s", 0.25),
        ] {
            expected.push(HostContract {
                id: format!("{prefix}{name}"),
                group: group.into(),
                min,
                max,
                default,
                unit,
                kind: Float {
                    exponent,
                    smoothing: Linear(10.0),
                },
            });
        }
    }
    // The effects group: switches are booleans, controls are normalized 0..1
    // except the LFO rates (Hz) and the delay time (ms).
    let rate = Float {
        exponent: 0.5,
        smoothing: Linear(50.0),
    };
    expected.extend(
        [
            ("dist_on", 0.0, 1.0, 0.0, "", Bool),
            ("dist_drive", 0.0, 1.0, 0.3, "", linear50),
            ("dist_mix", 0.0, 1.0, 1.0, "", linear50),
            ("fl_on", 0.0, 1.0, 0.0, "", Bool),
            ("fl_rate", 0.05, 5.0, 0.5, " Hz", rate),
            ("fl_depth", 0.0, 1.0, 0.5, "", linear50),
            ("fl_fb", 0.0, 0.9, 0.5, "", linear50),
            ("fl_mix", 0.0, 1.0, 0.5, "", linear50),
            ("ch_on", 0.0, 1.0, 0.0, "", Bool),
            ("ch_rate", 0.05, 5.0, 0.8, " Hz", rate),
            ("ch_depth", 0.0, 1.0, 0.5, "", linear50),
            ("ch_mix", 0.0, 1.0, 0.5, "", linear50),
            ("dly_on", 0.0, 1.0, 0.0, "", Bool),
            ("dly_time", 1.0, 2000.0, 350.0, " ms", rate),
            ("dly_fb", 0.0, 0.95, 0.35, "", linear50),
            ("dly_mix", 0.0, 1.0, 0.3, "", linear50),
            ("dly_pingpong", 0.0, 1.0, 0.0, "", Bool),
            ("rev_on", 0.0, 1.0, 0.0, "", Bool),
            ("rev_size", 0.0, 1.0, 0.5, "", linear50),
            ("rev_damp", 0.0, 1.0, 0.5, "", linear50),
            ("rev_mix", 0.0, 1.0, 0.3, "", linear50),
        ]
        .into_iter()
        .map(|(name, min, max, default, unit, kind)| HostContract {
            id: format!("fx_{name}"),
            group: "Effects".into(),
            min,
            max,
            default,
            unit,
            kind,
        }),
    );
    expected
}

fn close(actual: f32, expected: f32, context: &str) {
    assert!(
        (actual - expected).abs() <= expected.abs().max(1.0) * 1e-6,
        "{context}: {actual} != {expected}"
    );
}

#[test]
fn original_host_ranges_defaults_groups_units_and_smoothing_remain_compatible() {
    let params = SineParams::default();
    let host = params.param_map();
    let expected = original_host_contracts();
    assert_eq!(host.len(), 67);
    assert_eq!(expected.len(), 67);
    for contract in expected {
        let (_, pointer, group) = host.iter().find(|(id, _, _)| *id == contract.id).unwrap();
        assert_eq!(*group, contract.group, "{} group", contract.id);
        // Every pointer came from the borrowed params object, which outlives the reads.
        unsafe {
            close(pointer.preview_plain(0.0), contract.min, &contract.id);
            close(pointer.preview_plain(1.0), contract.max, &contract.id);
            close(
                pointer.default_plain_value(),
                contract.default,
                &contract.id,
            );
            assert_eq!(pointer.unit(), contract.unit, "{} unit", contract.id);
            match (pointer, contract.kind) {
                (
                    ParamPtr::FloatParam(pointer),
                    Kind::Float {
                        exponent,
                        smoothing,
                    },
                ) => {
                    assert_eq!((**pointer).step_count(), None, "{} continuous", contract.id);
                    let midpoint = (contract.min + contract.max) * 0.5;
                    close(
                        (**pointer).preview_normalized(midpoint),
                        0.5_f32.powf(exponent),
                        &contract.id,
                    );
                    match (&(**pointer).smoothed.style, smoothing) {
                        (SmoothingStyle::Linear(actual), Smoothing::Linear(expected))
                        | (SmoothingStyle::Logarithmic(actual), Smoothing::Logarithmic(expected)) =>
                        {
                            assert_eq!(*actual, expected, "{} smoothing time", contract.id);
                        }
                        (actual, _) => panic!("{} smoothing kind: {actual:?}", contract.id),
                    }
                }
                (ParamPtr::IntParam(pointer), Kind::Integer) => {
                    assert_eq!(
                        (**pointer).step_count(),
                        Some((contract.max - contract.min) as usize),
                        "{} integer steps",
                        contract.id
                    );
                    assert!(matches!((**pointer).smoothed.style, SmoothingStyle::None));
                }
                (ParamPtr::EnumParam(_), Kind::Enum) => {
                    assert_eq!(pointer.step_count(), Some(3), "{} enum steps", contract.id);
                }
                (ParamPtr::BoolParam(_), Kind::Bool) => {
                    assert_eq!(pointer.step_count(), Some(1), "{} bool steps", contract.id);
                }
                _ => panic!("{} parameter kind changed", contract.id),
            }
        }
    }
}

#[test]
fn original_flat_fields_remain_complete_and_distinct() {
    let params = SineParams::default();
    let serialized = serde_json::to_value(crate::ai::preset::PresetData::capture(&params)).unwrap();
    let actual: HashSet<_> = serialized
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut expected: HashSet<_> = FIELD_IDS.iter().map(|(field, _)| *field).collect();
    expected.extend(crate::ai::compatibility_tests::effect_names());
    expected.extend(["unison_spread1", "unison_spread2", "unison_spread3"]);
    expected.extend([
        "name",
        "schema_version",
        "tags",
        "category",
        "favorite",
        "provenance",
    ]);
    assert_eq!(actual, expected);
    assert_eq!(serialized["schema_version"], 2);
    assert_eq!(serialized["name"], "");
}

#[test]
fn original_host_display_and_input_conversions_remain_compatible() {
    let params = SineParams::default();
    for oscillator in [&params.osc1, &params.osc2, &params.osc3] {
        assert_eq!(
            oscillator
                .frequency
                .normalized_value_to_string(oscillator.frequency.preview_normalized(1500.0), true,),
            "1.50 kHz"
        );
        close(
            oscillator
                .frequency
                .string_to_normalized_value("1.5 kHz")
                .unwrap(),
            oscillator.frequency.preview_normalized(1500.0),
            "frequency input",
        );
        assert_eq!(
            oscillator
                .gain
                .normalized_value_to_string(oscillator.gain.preview_normalized(0.5), true),
            "-6.02 dB"
        );
        close(
            oscillator.gain.string_to_normalized_value("-6 dB").unwrap(),
            oscillator.gain.preview_normalized(0.501_187_2),
            "gain input",
        );
        assert_eq!(
            oscillator.phase.normalized_value_to_string(0.5, true),
            "180°"
        );
        close(
            oscillator.phase.string_to_normalized_value("180°").unwrap(),
            0.5,
            "phase input",
        );
        assert_eq!(
            oscillator.detune.normalized_value_to_string(0.5625, true),
            "12.5 cents"
        );
        assert_eq!(
            oscillator
                .unison_blend
                .normalized_value_to_string(0.125, true),
            "12.5"
        );
        assert_eq!(
            oscillator
                .unison_volume
                .normalized_value_to_string(0.75, true),
            "75.0"
        );
    }
    assert_eq!(
        params
            .filter
            .cutoff
            .normalized_value_to_string(params.filter.cutoff.preview_normalized(1500.0), true),
        "1.5 kHz"
    );
    assert_eq!(
        params
            .filter
            .resonance
            .normalized_value_to_string(0.5, true),
        "50%"
    );
    for envelope in [&params.adsr, &params.filter_env] {
        assert_eq!(
            envelope
                .attack
                .normalized_value_to_string(envelope.attack.preview_normalized(0.025), true),
            "0.025 s"
        );
        assert_eq!(
            envelope.sustain.normalized_value_to_string(0.5, true),
            "50.0%"
        );
    }
}

struct CatalogueContext<'a> {
    params: &'a SineParams,
    host: &'a [(String, ParamPtr, String)],
    contracts: &'a [HostContract],
    seen_pointers: &'a mut HashSet<String>,
}

fn check_numeric_metadata(field: &str, metadata: &ParameterMetadata, contract: &HostContract) {
    let expected_kind = if matches!(contract.kind, Kind::Integer) {
        ParameterKind::Integer
    } else {
        ParameterKind::Float
    };
    assert_eq!(metadata.kind, expected_kind, "{field} type");
    close(metadata.min.unwrap() as f32, contract.min, field);
    close(metadata.max.unwrap() as f32, contract.max, field);
    close(
        metadata.default.as_f64().unwrap() as f32,
        contract.default,
        field,
    );
    assert!(metadata.choices.is_empty(), "{field} numeric choices");
    assert!(metadata.aliases.is_empty(), "{field} numeric aliases");
}

fn check_bool_metadata(field: &str, metadata: &ParameterMetadata, contract: &HostContract) {
    assert_eq!(metadata.kind, ParameterKind::Bool, "{field} type");
    assert_eq!(metadata.min, None, "{field} minimum");
    assert_eq!(metadata.max, None, "{field} maximum");
    assert_eq!(metadata.default, json!(contract.default != 0.0));
    assert_eq!(metadata.choices, ["off", "on"], "{field} choices");
    assert!(metadata.aliases.is_empty(), "{field} aliases");
}

fn check_enum_metadata(field: &str, metadata: &ParameterMetadata, contract: &HostContract) {
    let (kind, choices, aliases): (_, &[&str], &[(&str, &str)]) = if field == "filter_mode" {
        (
            ParameterKind::FilterMode,
            &["lowpass", "highpass", "bandpass", "notch"],
            &[("lp", "lowpass"), ("hp", "highpass"), ("bp", "bandpass")],
        )
    } else {
        (
            ParameterKind::Waveform,
            &["sine", "square", "triangle", "sawtooth"],
            &[
                ("sin", "sine"),
                ("sqr", "square"),
                ("tri", "triangle"),
                ("saw", "sawtooth"),
            ],
        )
    };
    assert_eq!(metadata.kind, kind, "{field} enum type");
    assert_eq!(metadata.choices, choices, "{field} enum choices");
    assert_eq!(
        metadata.default, choices[contract.default as usize],
        "{field} enum default"
    );
    assert_eq!(metadata.aliases, aliases, "{field} enum aliases");
}

fn check_catalogue_entry(ctx: &mut CatalogueContext<'_>, field: &str, host_id: &str) {
    let descriptor = CATALOG
        .iter()
        .find(|descriptor| descriptor.name == field)
        .unwrap();
    let (_, expected_pointer, _) = ctx.host.iter().find(|(id, _, _)| id == host_id).unwrap();
    assert_eq!(descriptor.host_id, host_id, "{field} host ID");
    let actual_pointer = descriptor.host_parameter(ctx.params).as_ptr();
    assert_eq!(actual_pointer, *expected_pointer, "{field} pointer");
    assert!(
        ctx.seen_pointers.insert(format!("{actual_pointer:?}")),
        "{field} duplicate pointer"
    );
    assert_eq!(descriptor.id.descriptor().name, field);
    let contract = ctx
        .contracts
        .iter()
        .find(|contract| contract.id == host_id)
        .unwrap();
    let metadata = descriptor.metadata(ctx.params);
    match contract.kind {
        Kind::Float { .. } | Kind::Integer => check_numeric_metadata(field, &metadata, contract),
        Kind::Bool => check_bool_metadata(field, &metadata, contract),
        Kind::Enum => check_enum_metadata(field, &metadata, contract),
    }
    assert!(
        !descriptor.description.trim().is_empty(),
        "{field} description"
    );
}

#[test]
fn catalogue_resolves_the_independent_original_names_ids_types_and_bounds() {
    let params = SineParams::default();
    let host = params.param_map();
    let contracts = original_host_contracts();
    assert_eq!(CATALOG.len(), 67);
    let actual: HashSet<_> = CATALOG.iter().map(|descriptor| descriptor.name).collect();
    let expected: HashSet<_> = FIELD_IDS.iter().map(|(field, _)| *field).collect();
    assert_eq!(actual, expected);
    let mut seen_pointers = HashSet::new();
    let mut ctx = CatalogueContext {
        params: &params,
        host: &host,
        contracts: &contracts,
        seen_pointers: &mut seen_pointers,
    };
    for (field, host_id) in FIELD_IDS {
        check_catalogue_entry(&mut ctx, field, host_id);
    }
}

// All 67 values differ from their original defaults, with different values in
// each group so a mistaken cross-oscillator/envelope/effects mapping cannot
// agree by chance.
const NONDEFAULT: &str = r#"{
    "name": "Parameter Adapter Contract", "schema_version": 2,
    "waveform1":"triangle", "frequency1":1234.5, "detune1":-21.25,
    "phase1":0.17, "gain1":0.29, "octave1":2, "unison_voices1":6,
    "unison_detune1":27.5, "unison_blend1":0.62, "unison_volume1":0.83, "unison_spread1":0.15,
    "waveform2":"square", "frequency2":777.0, "detune2":9.75,
    "phase2":0.38, "gain2":0.43, "octave2":3, "unison_voices2":4,
    "unison_detune2":13.0, "unison_blend2":0.27, "unison_volume2":0.74, "unison_spread2":0.35,
    "waveform3":"sawtooth", "frequency3":333.0, "detune3":-38.0,
    "phase3":0.91, "gain3":0.67, "octave3":-3, "unison_voices3":7,
    "unison_detune3":41.0, "unison_blend3":0.89, "unison_volume3":0.51, "unison_spread3":0.78,
    "filter_mode":"highpass", "filter_cutoff":3210.0, "filter_resonance":0.47,
    "filter_drive":3.4, "filter_env_amount":-4.25,
    "attack":0.019, "decay":0.43, "sustain":0.61, "release":0.88,
    "filter_attack":0.038, "filter_decay":0.94, "filter_sustain":0.36, "filter_release":2.31,
    "fx_dist_on":true, "fx_dist_drive":0.71, "fx_dist_mix":0.83,
    "fx_fl_on":true, "fx_fl_rate":1.25, "fx_fl_depth":0.66, "fx_fl_fb":0.72, "fx_fl_mix":0.58,
    "fx_ch_on":true, "fx_ch_rate":2.4, "fx_ch_depth":0.44, "fx_ch_mix":0.37,
    "fx_dly_on":true, "fx_dly_time":512.5, "fx_dly_fb":0.55, "fx_dly_mix":0.69, "fx_dly_pingpong":true,
    "fx_rev_on":true, "fx_rev_size":0.81, "fx_rev_damp":0.23, "fx_rev_mix":0.47
}"#;

fn constructed_nondefault_params(values: &Value) -> SineParams {
    // Nice-plug deliberately hides direct atomic setters. Public constructors
    // provide independently initialized host atomics for capture/readback tests.
    let contracts = original_host_contracts();
    let float = |field: &str| {
        let host_id = FIELD_IDS.iter().find(|(name, _)| *name == field).unwrap().1;
        let contract = contracts
            .iter()
            .find(|contract| contract.id == host_id)
            .unwrap();
        let Kind::Float { exponent, .. } = contract.kind else {
            panic!("{field} float")
        };
        let range = if exponent == 1.0 {
            FloatRange::Linear {
                min: contract.min,
                max: contract.max,
            }
        } else {
            FloatRange::Skewed {
                min: contract.min,
                max: contract.max,
                factor: exponent,
            }
        };
        FloatParam::new(field, values[field].as_f64().unwrap() as f32, range)
    };
    let mut params = SineParams::default();
    for (oscillator, number) in [
        (&mut params.osc1, 1),
        (&mut params.osc2, 2),
        (&mut params.osc3, 3),
    ] {
        oscillator.waveform = EnumParam::new(
            "Waveform",
            match values[format!("waveform{number}")].as_str().unwrap() {
                "sine" => crate::Waveform::Sine,
                "square" => crate::Waveform::Square,
                "triangle" => crate::Waveform::Triangle,
                "sawtooth" => crate::Waveform::Sawtooth,
                _ => panic!("invalid independent waveform fixture"),
            },
        );
        oscillator.frequency = float(&format!("frequency{number}"));
        oscillator.detune = float(&format!("detune{number}"));
        oscillator.phase = float(&format!("phase{number}"));
        oscillator.gain = float(&format!("gain{number}"));
        oscillator.octave = IntParam::new(
            "Octave",
            values[format!("octave{number}")].as_i64().unwrap() as i32,
            IntRange::Linear { min: -4, max: 4 },
        );
        oscillator.unison_voices = IntParam::new(
            "Unison Voices",
            values[format!("unison_voices{number}")].as_i64().unwrap() as i32,
            IntRange::Linear { min: 1, max: 8 },
        );
        oscillator.unison_detune = float(&format!("unison_detune{number}"));
        oscillator.unison_blend = float(&format!("unison_blend{number}"));
        oscillator.unison_volume = float(&format!("unison_volume{number}"));
        oscillator.unison_spread = float(&format!("unison_spread{number}"));
    }
    params.filter.mode = EnumParam::new("Filter Mode", crate::FilterMode::HighPass);
    params.filter.cutoff = float("filter_cutoff");
    params.filter.resonance = float("filter_resonance");
    params.filter.drive = float("filter_drive");
    params.filter.env_amount = float("filter_env_amount");
    params.adsr.attack = float("attack");
    params.adsr.decay = float("decay");
    params.adsr.sustain = float("sustain");
    params.adsr.release = float("release");
    params.filter_env.attack = float("filter_attack");
    params.filter_env.decay = float("filter_decay");
    params.filter_env.sustain = float("filter_sustain");
    params.filter_env.release = float("filter_release");
    let boolean = |field: &str| BoolParam::new(field, values[field].as_bool().unwrap());
    params.effects.dist_on = boolean("fx_dist_on");
    params.effects.dist_drive = float("fx_dist_drive");
    params.effects.dist_mix = float("fx_dist_mix");
    params.effects.flanger_on = boolean("fx_fl_on");
    params.effects.flanger_rate = float("fx_fl_rate");
    params.effects.flanger_depth = float("fx_fl_depth");
    params.effects.flanger_feedback = float("fx_fl_fb");
    params.effects.flanger_mix = float("fx_fl_mix");
    params.effects.chorus_on = boolean("fx_ch_on");
    params.effects.chorus_rate = float("fx_ch_rate");
    params.effects.chorus_depth = float("fx_ch_depth");
    params.effects.chorus_mix = float("fx_ch_mix");
    params.effects.delay_on = boolean("fx_dly_on");
    params.effects.delay_time = float("fx_dly_time");
    params.effects.delay_feedback = float("fx_dly_fb");
    params.effects.delay_mix = float("fx_dly_mix");
    params.effects.delay_pingpong = boolean("fx_dly_pingpong");
    params.effects.reverb_on = boolean("fx_rev_on");
    params.effects.reverb_size = float("fx_rev_size");
    params.effects.reverb_damp = float("fx_rev_damp");
    params.effects.reverb_mix = float("fx_rev_mix");
    params
}

fn assert_json_value(actual: &Value, expected: &Value, field: &str) {
    if let (Some(actual), Some(expected)) = (actual.as_f64(), expected.as_f64()) {
        close(actual as f32, expected as f32, field);
    } else {
        assert_eq!(actual, expected, "{field}");
    }
}

#[test]
fn every_nondefault_typed_read_write_capture_and_preset_adapter_agrees() {
    let values: Value = serde_json::from_str(NONDEFAULT).unwrap();
    let initialized = constructed_nondefault_params(&values);
    let default = SineParams::default();
    let default_hosts = default.param_map();
    let captured = serde_json::to_value(PresetData::capture(&initialized)).unwrap();
    let default_capture = serde_json::to_value(PresetData::capture(&default)).unwrap();
    let preset: PresetData = serde_json::from_str(NONDEFAULT).unwrap();
    let mut batch = Vec::new();
    preset
        .apply(&default, &mut |event| batch.push(event))
        .unwrap();
    assert_eq!(batch.len(), 67 * 3);
    for (field, host_id) in FIELD_IDS {
        assert_ne!(
            values[field], default_capture[field],
            "{field} must be nondefault"
        );
        let descriptor = CATALOG
            .iter()
            .find(|descriptor| descriptor.name == field)
            .unwrap();
        let typed = descriptor.id.read_effective(&initialized);
        assert_json_value(&typed.to_json(), &values[field], field);
        assert_json_value(&captured[field], &values[field], field);
        let write = ParameterWrite::new(&default, field, &values[field]).unwrap();
        assert_eq!(write.id(), descriptor.id);
        assert!(!write.is_applied(&default), "{field} premature readback");
        assert!(
            write.is_applied(&initialized),
            "{field} nondefault readback"
        );
        let typed_write = ParameterWrite::from_value(&default, descriptor.id, typed).unwrap();
        close(typed_write.normalized(), write.normalized(), field);
        let mut events = Vec::new();
        write
            .emit(&default, &mut |event| events.push(event))
            .unwrap();
        let (_, expected_pointer, _) = default_hosts
            .iter()
            .find(|(id, _, _)| id == host_id)
            .unwrap();
        let [
            RawParamEvent::BeginSetParameter(begin),
            RawParamEvent::SetParameterNormalized(set, normalized),
            RawParamEvent::EndSetParameter(end),
        ] = events.as_slice()
        else {
            panic!("{field} unbalanced individual gesture");
        };
        assert_eq!(*begin, *expected_pointer, "{field} begin pointer");
        assert_eq!(*set, *expected_pointer, "{field} set pointer");
        assert_eq!(*end, *expected_pointer, "{field} end pointer");
        let batch_normalized = batch
            .iter()
            .find_map(|event| match event {
                RawParamEvent::SetParameterNormalized(pointer, value)
                    if pointer == expected_pointer =>
                {
                    Some(*value)
                }
                _ => None,
            })
            .unwrap();
        close(*normalized, batch_normalized, field);
    }
    assert_eq!(captured["name"], "");
    assert_eq!(captured["schema_version"], 2);
}

#[test]
fn all_historical_enum_aliases_keep_their_original_host_values() {
    let params = SineParams::default();
    for oscillator in 1..=3 {
        for (alias, index) in [(" SIN ", 0.0), ("sqr", 1.0), (" TRI ", 2.0), ("saw", 3.0)] {
            let write =
                ParameterWrite::new(&params, &format!("waveform{oscillator}"), &json!(alias))
                    .unwrap();
            close(write.normalized(), index / 3.0, alias);
        }
    }
    for (alias, index) in [
        ("lp", 0.0),
        (" Low-Pass ", 0.0),
        ("low_pass", 0.0),
        ("low pass", 0.0),
        ("hp", 1.0),
        (" High-Pass ", 1.0),
        ("high_pass", 1.0),
        ("high pass", 1.0),
        ("bp", 2.0),
        (" Band-Pass ", 2.0),
        ("band_pass", 2.0),
        ("band pass", 2.0),
        (" NOTCH ", 3.0),
    ] {
        let write = ParameterWrite::new(&params, "filter_mode", &json!(alias)).unwrap();
        close(write.normalized(), index / 3.0, alias);
    }
}

fn check_typed_value_rejections(
    params: &SineParams,
    descriptor: &crate::parameter_access::ParameterDescriptor,
) {
    let metadata = descriptor.metadata(params);
    let wrong = match metadata.kind {
        ParameterKind::Float | ParameterKind::Integer => {
            ParameterValue::Waveform(crate::Waveform::Sine)
        }
        ParameterKind::Bool | ParameterKind::Waveform | ParameterKind::FilterMode => {
            ParameterValue::Float(0.5)
        }
    };
    assert!(
        ParameterWrite::from_value(params, descriptor.id, wrong).is_err(),
        "{} wrong typed value",
        descriptor.name,
    );
    if metadata.kind != ParameterKind::Float {
        return;
    }
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(
            ParameterWrite::from_value(params, descriptor.id, ParameterValue::Float(invalid))
                .is_err(),
            "{} nonfinite typed value",
            descriptor.name,
        );
    }
}

#[test]
fn typed_values_reject_wrong_parameter_kinds_and_nonfinite_floats() {
    let params = SineParams::default();
    for descriptor in &CATALOG {
        check_typed_value_rejections(&params, descriptor);
    }
}

struct ExtremeWrite {
    extreme: i32,
    expected: f32,
    raw: Value,
}

fn assert_extreme_gesture(
    params: &SineParams,
    field: &str,
    expected_pointer: &ParamPtr,
    case: &ExtremeWrite,
) {
    let ExtremeWrite {
        extreme,
        expected,
        raw,
    } = case;
    let parsed = ParameterWrite::new(params, field, raw).unwrap();
    let typed =
        ParameterWrite::from_value(params, parsed.id(), ParameterValue::Int(*extreme)).unwrap();
    for write in [parsed, typed] {
        assert_eq!(write.normalized(), *expected, "{field}: {raw}");
        let mut events = Vec::new();
        write.emit(params, &mut |event| events.push(event)).unwrap();
        let [
            RawParamEvent::BeginSetParameter(begin),
            RawParamEvent::SetParameterNormalized(set, normalized),
            RawParamEvent::EndSetParameter(end),
        ] = events.as_slice()
        else {
            panic!("{field} unbalanced extreme integer gesture");
        };
        assert_eq!(*begin, *expected_pointer, "{field} begin");
        assert_eq!(*set, *expected_pointer, "{field} set");
        assert_eq!(*end, *expected_pointer, "{field} end");
        assert_eq!(*normalized, *expected, "{field}: {raw} emitted");
    }
}

fn assert_extreme_bounds(params: &SineParams, field: &str, expected_pointer: &ParamPtr) {
    for (extreme, expected) in [(i32::MIN, 0.0), (i32::MAX, 1.0)] {
        for raw in [json!(extreme), json!(extreme.to_string())] {
            assert_extreme_gesture(
                params,
                field,
                expected_pointer,
                &ExtremeWrite {
                    extreme,
                    expected,
                    raw,
                },
            );
        }
    }
}

fn assert_rounded_writes(params: &SineParams, field: &str, rounded_positive_half: f32) {
    let rounded = ParameterWrite::new(params, field, &json!(1.5)).unwrap();
    close(rounded.normalized(), rounded_positive_half, field);
    assert!(ParameterWrite::new(params, field, &json!("1.5")).is_err());
    // Negative numeric ties remain away from zero; unison then clamps at 1.
    let negative = ParameterWrite::new(params, field, &json!(-1.5)).unwrap();
    close(
        negative.normalized(),
        if field.starts_with("octave") {
            0.25
        } else {
            0.0
        },
        field,
    );
}

#[test]
fn representable_integer_extremes_clamp_before_host_range_arithmetic() {
    let params = SineParams::default();
    let host = params.param_map();
    for (field, host_id, rounded_positive_half) in [
        ("octave1", "osc1_octave", 0.75),
        ("octave2", "osc2_octave", 0.75),
        ("octave3", "osc3_octave", 0.75),
        ("unison_voices1", "osc1_unison_voices", 1.0 / 7.0),
        ("unison_voices2", "osc2_unison_voices", 1.0 / 7.0),
        ("unison_voices3", "osc3_unison_voices", 1.0 / 7.0),
    ] {
        let (_, expected_pointer, _) = host.iter().find(|(id, _, _)| id == host_id).unwrap();
        // Both extremes are valid, representable i32 input. Nice-plug's integer
        // normalization subtracts the range minimum before clamping;
        // forwarding these extremes directly used to overflow/wrap.
        assert_extreme_bounds(&params, field, expected_pointer);
        assert_rounded_writes(&params, field, rounded_positive_half);
    }
}

#[test]
fn rounded_json_integers_must_fit_both_i32_bounds() {
    for value in [-2147483648.6, 2147483647.6] {
        assert!(super::as_i32(&serde_json::json!(value)).is_err());
    }
}
