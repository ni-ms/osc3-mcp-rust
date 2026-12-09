use super::{BASS, FIELD_IDS, PLUCK, PresetData};
use crate::tests::support::{off, on, render, synth};
use crate::{FilterMode, SineParams, Waveform};
use nice_plug::prelude::*;
use std::sync::Arc;

/// A settled host patch: enum/int values and the float smoother values consumed
/// by the actual process path. This needs no private Nice-plug mutation API.
fn settled_params(params: &mut SineParams, preset: &PresetData) {
    let wave = |value: &str| match value {
        "sine" => Waveform::Sine,
        "square" => Waveform::Square,
        "triangle" => Waveform::Triangle,
        "sawtooth" => Waveform::Sawtooth,
        _ => panic!("invalid fixture waveform"),
    };
    for (osc, waveform, octave, voices) in [
        (
            &mut params.osc1,
            &preset.waveform1,
            preset.octave1,
            preset.unison_voices1,
        ),
        (
            &mut params.osc2,
            &preset.waveform2,
            preset.octave2,
            preset.unison_voices2,
        ),
        (
            &mut params.osc3,
            &preset.waveform3,
            preset.octave3,
            preset.unison_voices3,
        ),
    ] {
        osc.waveform = EnumParam::new("Waveform", wave(waveform));
        osc.octave = IntParam::new("Octave", octave, IntRange::Linear { min: -4, max: 4 });
        osc.unison_voices =
            IntParam::new("Unison Voices", voices, IntRange::Linear { min: 1, max: 8 });
    }
    params.filter.mode = EnumParam::new(
        "Filter Mode",
        match preset.filter_mode.as_str() {
            "lowpass" => FilterMode::LowPass,
            "highpass" => FilterMode::HighPass,
            "bandpass" => FilterMode::BandPass,
            "notch" => FilterMode::Notch,
            _ => panic!("invalid fixture filter mode"),
        },
    );
    let values = serde_json::to_value(preset).unwrap();
    for (id, pointer, _) in params.param_map() {
        if let nice_plug::params::internals::ParamPtr::FloatParam(pointer) = pointer {
            // Effects params postdate these fixtures; their missing preset keys
            // deserialize to the bypassed defaults, so leaving their smoothers
            // alone keeps the historical render unchanged.
            let Some((field, _)) = FIELD_IDS.iter().find(|(_, host_id)| *host_id == id) else {
                continue;
            };
            // params owns the pointee; this only prepares the settled test patch.
            unsafe { &*pointer }
                .smoothed
                .reset(values[field].as_f64().unwrap() as f32);
        }
    }
}

fn render_phrase(text: Option<&str>, sample_rate: f32) -> Vec<f32> {
    let mut synth = synth(sample_rate);
    if let Some(text) = text {
        settled_params(
            Arc::get_mut(&mut synth.params).unwrap(),
            &serde_json::from_str(text).unwrap(),
        );
    }
    let mut samples =
        render(&mut synth, 2048, vec![on(48, 0), on(55, 137), on(60, 401)])[0].clone();
    samples.extend_from_slice(&render(&mut synth, 2048, vec![])[0]);
    samples.extend_from_slice(
        &render(
            &mut synth,
            2048,
            vec![off(48, 51), off(55, 183), off(60, 311)],
        )[0],
    );
    samples.extend_from_slice(&render(&mut synth, 2048, vec![])[0]);
    samples
}

fn compare_audio(text: Option<&str>, sample_rate: f32, baseline: &[u8]) {
    let actual = render_phrase(text, sample_rate);
    assert_eq!(baseline.len(), actual.len() * 4);
    let mut squared_error = 0.0_f64;
    for (index, (sample, bytes)) in actual.iter().zip(baseline.as_chunks::<4>().0).enumerate() {
        let expected = f32::from_le_bytes(*bytes);
        let error = (*sample - expected).abs();
        assert!(sample.is_finite());
        assert!(
            error <= 2e-4,
            "{sample_rate} Hz sample {index}: {sample} != {expected}"
        );
        squared_error += f64::from(error).powi(2);
    }
    assert!((squared_error / actual.len() as f64).sqrt() <= 2e-5);
}

#[test]
fn default_patch_matches_pre_reliability_audio_baseline() {
    compare_audio(
        None,
        44100.0,
        include_bytes!("../../tests/fixtures/audio-default-44100.f32le"),
    );
    compare_audio(
        None,
        48000.0,
        include_bytes!("../../tests/fixtures/audio-default-48000.f32le"),
    );
}

#[test]
fn nondefault_v2_patch_matches_pre_reliability_audio_baseline() {
    compare_audio(
        Some(PLUCK),
        44100.0,
        include_bytes!("../../tests/fixtures/audio-pluck-44100.f32le"),
    );
    compare_audio(
        Some(PLUCK),
        48000.0,
        include_bytes!("../../tests/fixtures/audio-pluck-48000.f32le"),
    );
}

#[test]
fn historical_v1_patch_matches_pre_reliability_audio_baseline() {
    compare_audio(
        Some(BASS),
        44100.0,
        include_bytes!("../../tests/fixtures/audio-bass-44100.f32le"),
    );
    compare_audio(
        Some(BASS),
        48000.0,
        include_bytes!("../../tests/fixtures/audio-bass-48000.f32le"),
    );
}
