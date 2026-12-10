mod support;
use nice_plug::prelude::*;
use osc3_mcp_rust::{PeakMeter, SineParams, SineSynth};
use std::collections::HashSet;
use support::*;

#[test]
fn plugin_identity_and_layout_stay_compatible() {
    assert_eq!(SineSynth::CLAP_ID, "com.yourdomain.triple-osc-synth");
    assert_eq!(SineSynth::VST3_CLASS_ID, *b"TriOscSynth2025!");
    assert_eq!(SineSynth::AUDIO_IO_LAYOUTS.len(), 1);
    assert!(SineSynth::AUDIO_IO_LAYOUTS[0].main_input_channels.is_none());
    assert_eq!(
        SineSynth::AUDIO_IO_LAYOUTS[0]
            .main_output_channels
            .unwrap()
            .get(),
        2
    );
}
#[test]
fn host_parameter_ids_are_unique_and_stable() {
    let params = SineParams::default();
    let actual: HashSet<_> = params
        .param_map()
        .into_iter()
        .map(|(id, _, _)| id)
        .collect();
    let mut expected = HashSet::new();
    for n in 1..=3 {
        for field in [
            "waveform",
            "freq",
            "detune",
            "phase",
            "gain",
            "octave",
            "unison_voices",
            "unison_detune",
            "unison_blend",
            "unison_volume",
            "unison_spread",
        ] {
            expected.insert(format!("osc{n}_{field}"));
        }
    }
    for field in ["mode", "cutoff", "resonance", "drive", "env_amount"] {
        expected.insert(format!("filter_{field}"));
    }
    for field in ["attack", "decay", "sustain", "release"] {
        expected.insert(field.into());
        expected.insert(format!("fenv_{field}"));
    }
    for field in [
        "fx_dist_on",
        "fx_dist_drive",
        "fx_dist_mix",
        "fx_fl_on",
        "fx_fl_rate",
        "fx_fl_depth",
        "fx_fl_fb",
        "fx_fl_mix",
        "fx_ch_on",
        "fx_ch_rate",
        "fx_ch_depth",
        "fx_ch_mix",
        "fx_dly_on",
        "fx_dly_time",
        "fx_dly_fb",
        "fx_dly_mix",
        "fx_dly_pingpong",
        "fx_rev_on",
        "fx_rev_size",
        "fx_rev_damp",
        "fx_rev_mix",
    ] {
        expected.insert(field.into());
    }
    assert_eq!(actual, expected);
    assert_eq!(params.param_map().len(), 67);
}
#[test]
fn no_midi_produces_silence() {
    for sr in [22050.0, 44100.0, 48000.0, 96000.0] {
        assert!(
            render(&mut synth(sr), 512, vec![])
                .iter()
                .flatten()
                .all(|&s| s == 0.0)
        );
    }
}
#[test]
fn midi_note_produces_bounded_stereo() {
    for sr in [22050.0, 44100.0, 48000.0, 96000.0] {
        let audio = render(&mut synth(sr), 4096, vec![on(69, 0)]);
        assert!(audio[0].iter().any(|s| s.abs() > 0.01));
        assert!(audio[1].iter().any(|s| s.abs() > 0.01));
        assert!(audio[0].iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        assert!(audio[1].iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    }
}
#[test]
fn note_off_releases_to_silence() {
    let mut s = synth(44100.0);
    render(&mut s, 4096, vec![on(60, 0)]);
    render(&mut s, 4096, vec![off(60, 0)]);
    for _ in 0..12 {
        render(&mut s, 4096, vec![]);
    }
    assert!(render(&mut s, 128, vec![])[0].iter().all(|&x| x == 0.0));
}
#[test]
fn unrelated_note_off_does_not_silence_held_note() {
    let mut s = synth(44100.0);
    render(&mut s, 4096, vec![on(60, 0)]);
    let audio = render(&mut s, 4096, vec![off(61, 0)]);
    assert!(audio[0].iter().any(|s| s.abs() > 0.01));
}
#[test]
fn reset_stops_all_voices() {
    let mut s = synth(44100.0);
    render(&mut s, 4096, vec![on(60, 0), on(64, 0), on(67, 0)]);
    s.reset();
    assert!(render(&mut s, 512, vec![])[0].iter().all(|&x| x == 0.0));
}
#[test]
fn note_on_obeys_sample_offset() {
    let audio = render(&mut synth(44100.0), 2048, vec![on(69, 512)]);
    assert!(audio[0][..512].iter().all(|&x| x == 0.0));
    assert!(audio[0][600..].iter().any(|s| s.abs() > 0.01));
}
#[test]
fn rendering_is_independent_of_block_size() {
    let mut a = synth(44100.0);
    let mut b = synth(44100.0);
    let full = render(&mut a, 2048, vec![on(69, 0)]);
    let mut chunks = render(&mut b, 256, vec![on(69, 0)])[0].clone();
    for _ in 1..8 {
        chunks.extend(render(&mut b, 256, vec![])[0].iter());
    }
    assert_eq!(full[0], chunks);
}
#[test]
fn polyphony_overflow_remains_finite_and_bounded() {
    let audio = render(
        &mut synth(48000.0),
        4096,
        (40..80).map(|note| on(note, 0)).collect(),
    );
    assert!(audio[0].iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    assert!(audio[1].iter().all(|s| s.is_finite() && s.abs() <= 1.0));
    assert!(audio[0].iter().any(|s| s.abs() > 0.1));
}
#[test]
fn peak_meter_publishes_between_threads() {
    let peak = std::sync::Arc::new(PeakMeter::default());
    assert_eq!(peak.load(), 0.0);
    let writer = peak.clone();
    std::thread::spawn(move || writer.store(0.375))
        .join()
        .unwrap();
    assert_eq!(peak.load(), 0.375);
}
#[test]
fn timed_note_on_and_off_in_same_block_render_then_release() {
    let audio = render(&mut synth(44100.0), 4096, vec![on(69, 256), off(69, 2048)]);
    assert!(audio[0][..256].iter().all(|&x| x == 0.0));
    assert!(audio[0][512..2048].iter().any(|x| x.abs() > 0.01));
    assert!(audio[0][2048..].iter().any(|x| x.abs() > 0.01));
}
#[test]
fn choke_releases_all_notes() {
    let mut s = synth(44100.0);
    render(&mut s, 1024, vec![on(60, 0), on(64, 0)]);
    render(
        &mut s,
        4096,
        vec![NoteEvent::Choke {
            timing: 0,
            voice_id: nice_plug::midi::VoiceID::Wildcard,
            channel: nice_plug::midi::Channel::Number(0),
            key: nice_plug::midi::Key::Number(60),
        }],
    );
    for _ in 0..12 {
        render(&mut s, 4096, vec![]);
    }
    assert!(render(&mut s, 128, vec![])[0].iter().all(|&x| x == 0.0));
}
